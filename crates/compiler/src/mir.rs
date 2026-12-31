//! Typed, non-SSA control flow. Calls and checked operations have an implicit
//! failure exit: propagate the status without committing the destination.
use crate::{
    Analysis, Ast, CompileError, Kind, Layout, LayoutKind, MathConst, MathFn, NodeId, Semantics,
    Span, StdFn, Symbol, Syntax, Type,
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
    pub async_entry: bool,
}

#[derive(Debug)]
pub struct Function {
    // Parameters occupy the first arity locals.
    // For closures (`is_closure == true`), local 0 is the GC-managed environment pointer.
    // For async poll state machines (`is_async_poll == true`), local 0 is the GC-managed Task<R> pointer.
    pub is_closure: bool,
    pub is_async_poll: bool,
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
    Fail(Local, Span),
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
    Result {
        error: bool,
        payload: Local,
    },
    Tag(Local),
    ResultPayload {
        source: Local,
        error: bool,
    },
    Enum {
        tag: usize,
        payload: Option<Local>,
    },
    EnumTag(Local),
    EnumPayload {
        source: Local,
        tag: usize,
    },
    Propagate(Local),
    Payload(Local),
    // Last use of an earlier operand on an arm that returns from the function.
    EndBorrow,
    Project(Local, usize),
    // Keep the old aggregate live until this non-collecting commit.
    Replace(Local),
    Int(i64),
    Float(u64),
    Bool(bool),
    Str(String),
    Copy(Local),
    Unary(Kind, Local),
    Binary(Kind, Local, Local),
    FnRef(usize),
    Closure(usize, Vec<Local>),
    ClosureLoad {
        env: Local,
        scalar_off: usize,
        managed_off: usize,
    },
    Call(usize, Vec<Local>),
    CallIndirect(Local, Vec<Local>),
    Print(Local),
    Write(Local),
    Flush,
    ReadLine,
    Input(Option<Local>),
    ToStr(Local),
    ParseInt(Local),
    ToInt(Local),
    IntToFloat(Local),
    ParseFloat(Local),
    ToFloat(Local),
    FloatToInt(Local),
    MathUnary(MathFn, Local),
    MathBinary(MathFn, Local, Local),
    ArrayNew(Vec<Local>),
    ListNew,
    ListLen(Local),
    ListGet(Local, Local),
    ListGetOpt(Local, Local),
    ListSet(Local, Local, Local),
    ListPush(Local, Local),
    ListPop(Local),
    ListInsert(Local, Local, Local),
    ListRemove(Local, Local),
    ListClear(Local),
    ListContains(Local, Local),
    ListJoin(Local, Local),
    MapNew,
    MapLen(Local),
    MapClear(Local),
    MapContains(Local, Local),
    MapInsert(Local, Local, Option<Local>),
    MapGet(Local, Local),
    MapRemove(Local, Local),
    MapKeys(Local),
    StrLen(Local),
    StrByteLen(Local),
    StrContains(Local, Local),
    StrStartsWith(Local, Local),
    StrEndsWith(Local, Local),
    StrTrim(Local),
    StrTrimStart(Local),
    StrTrimEnd(Local),
    StrToUpper(Local),
    StrToLower(Local),
    StrSplit(Local, Local),
    StrReplace(Local, Local, Local),
    StrRepeat(Local, Local),
    StrFind(Local, Local),
    StrSubstring(Local, Local, Local),
    StdCall(StdFn, Vec<Local>),
    TaskNew {
        poll_fn: usize,
        frame_s: usize,
        frame_m: usize,
        res_s: usize,
        res_m: usize,
        args: Vec<Local>,
    },
    TaskState(Local),
    TaskSave {
        task: Local,
        state: usize,
        child: Local,
        locals: Vec<(Local, usize, usize)>,
    },
    TaskLoadLocal {
        task: Local,
        scalar_off: usize,
        managed_off: usize,
    },
    TaskChild(Local),
    TaskPollChild(Local),
    TaskTakeResult(Local),
    TaskComplete {
        task: Local,
        value: Option<Local>,
    },
    TaskCancel(Local),
    TaskIsDone(Local),
}

pub(crate) fn unescape_literal(raw: &str) -> String {
    let inner = raw
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(raw);
    let mut chars = inner.chars();
    let mut s = String::new();
    while let Some(c) = chars.next() {
        s.push(if c == '\\' {
            match chars.next() {
                Some('n') => '\n',
                Some('r') => '\r',
                Some('t') => '\t',
                Some('0') => '\0',
                Some(c @ ('\\' | '"')) => c,
                Some(other) => other,
                None => '\\',
            }
        } else {
            c
        });
    }
    s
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
    let mut declarations: Vec<(NodeId, bool)> = Vec::new();
    for &id in &ast.roots {
        match &ast.nodes[id].syntax {
            Syntax::Function { type_params, .. } if type_params.is_empty() => {
                declarations.push((id, true))
            }
            Syntax::Impl { methods, .. } => {
                for &mid in methods {
                    if matches!(&ast.nodes[mid].syntax, Syntax::Function { type_params, .. } if type_params.is_empty())
                    {
                        declarations.push((mid, false));
                    }
                }
            }
            _ => {}
        }
    }
    let mono_base = declarations.len();
    let lambda_base = mono_base + facts.mono_instances.len();
    let poll_base = lambda_base + facts.lambdas.len();
    for (i, &(id, _)) in declarations.iter().enumerate() {
        indices[id] = Some(i);
    }
    let mut entry = None;
    let mut async_entry = false;
    let mut extra_poll_fns: Vec<Function> = Vec::new();
    let mut functions =
        Vec::with_capacity(declarations.len() + facts.mono_instances.len() + facts.lambdas.len());
    // Keep specialization indices stable for both direct calls and async constructors.
    let instances = declarations
        .into_iter()
        .map(|(id, top)| (id, top, None))
        .chain(
            facts
                .mono_instances
                .iter()
                .enumerate()
                .map(|(i, spec)| (spec.fn_id, false, Some(i))),
        )
        .chain(facts.lambdas.iter().map(|&(id, spec)| (id, false, spec)));
    for (index, (id, top_level, mono_spec)) in instances.enumerate() {
        let node = &ast.nodes[id];
        let (is_async, name, params, body, is_closure) = match &node.syntax {
            Syntax::Function {
                is_async,
                name,
                params,
                body,
                ..
            } => (is_async, name, params, body, false),
            Syntax::Lambda {
                is_async,
                params,
                body,
                ..
            } => (is_async, &node.span, params, body, true),
            _ => return Err(invalid("expected function")),
        };
        let arity = params.len() + usize::from(is_closure);
        let captures = facts
            .lambda_captures
            .get(&id)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let old_indices: Vec<_> = captures.iter().map(|&cap| (cap, indices[cap])).collect();
        if top_level && &text[name.start..name.end] == "main" {
            entry = Some(index);
            async_entry = *is_async;
        }
        let result = if is_closure {
            let ty = mono_spec
                .and_then(|i| facts.mono_instances[i].body_types[id])
                .or(facts.types[id]);
            let Some(Type::Fn(sig)) = ty else {
                return Err(invalid("missing closure signature"));
            };
            facts.layouts[sig].fields[0].ty
        } else {
            match mono_spec {
                Some(i) => facts.mono_instances[i].result_type,
                None => facts.types[id].ok_or_else(|| invalid("missing function type"))?,
            }
        };
        if *is_async {
            let Type::Task(task_layout_idx) = result else {
                return Err(invalid("async function must have Task<R> return type"));
            };
            let inner_result = facts.layouts[task_layout_idx].fields[0].ty;
            let [res_s, res_m] = inner_result.width(&facts.layouts);
            let poll_fn_idx = poll_base + extra_poll_fns.len();

            // Build the stackless poll state-machine function (`f$poll(task: Task<R>) -> int`).
            let mut pb = Builder {
                text,
                ast,
                facts,
                indices: &mut indices,
                pending: Vec::new(),
                loops: Vec::new(),
                cleanup_words: 0,
                current: 0,
                mono_base,
                mono_spec,
                async_result: Some(inner_result),
                async_propagate_slot: None,
                async_resumes: Vec::new(),
                function: Function {
                    is_closure: false,
                    is_async_poll: true,
                    arity: 1,
                    result: Type::Int,
                    locals: Vec::new(),
                    blocks: vec![Block::default()],
                },
            };
            let task_local = pb.local(result); // local 0: Task<R>
            let mut param_tys = Vec::with_capacity(params.len());
            let mut param_locals = Vec::with_capacity(arity);
            if is_closure {
                param_tys.push(Type::Str);
                param_locals.push((pb.local(Type::Str), Type::Str));
            }
            for &param in params {
                let pty = pb.ty(param).map_err(invalid)?;
                param_tys.push(pty);
                let slot = pb.local(pty);
                pb.indices[param] = Some(slot);
                param_locals.push((slot, pty));
            }
            if matches!(inner_result, Type::Result(_)) {
                pb.async_propagate_slot = Some(pb.local(inner_result));
            }
            // Reserve block 0 for the state dispatcher; start user body at block 1.
            let bb_start = pb.new_block();
            pb.current = bb_start;
            let mut p_s_off = 0usize;
            let mut p_m_off = 0usize;
            for &(slot, pty) in &param_locals {
                let w = pty.width(&facts.layouts);
                if w[0] > 0 || w[1] > 0 {
                    pb.emit(
                        slot,
                        Op::TaskLoadLocal {
                            task: task_local,
                            scalar_off: p_s_off,
                            managed_off: p_m_off,
                        },
                        *name,
                    );
                }
                p_s_off += w[0];
                p_m_off += w[1];
            }
            if is_closure {
                pb.load_captures(captures, 1, *name).map_err(invalid)?;
            }
            let fallthrough = pb.statements(*body);
            for (cap, old) in old_indices {
                pb.indices[cap] = old;
            }
            if pb.cleanup_words > MAX_BRANCH_CLEARS {
                return Err(CLEAR_LIMIT);
            }
            if fallthrough.map_err(invalid)? {
                pb.finish_return(None, *name).map_err(invalid)?;
            }

            // Compute suspension frame layout for all locals in `1..saved_local_count`.
            let saved_local_count = pb.function.locals.len();
            let mut saved_locals: Vec<(Local, usize, usize)> = Vec::new();
            let mut frame_s = 0usize;
            let mut frame_m = 0usize;
            for (l, ty) in pb
                .function
                .locals
                .iter()
                .enumerate()
                .take(saved_local_count)
                .skip(1)
            {
                let w = ty.width(&facts.layouts);
                if w[0] > 0 || w[1] > 0 {
                    saved_locals.push((l, frame_s, frame_m));
                    frame_s += w[0];
                    frame_m += w[1];
                }
            }

            // Patch every Op::TaskSave with the complete saved_locals map.
            for block in &mut pb.function.blocks {
                for inst in &mut block.instructions {
                    if let Op::TaskSave { locals, .. } = &mut inst.op {
                        *locals = saved_locals.clone();
                    }
                }
            }

            // Populate each resume block: restore all saved locals, re-poll child, take result or stay pending.
            let resumes = std::mem::take(&mut pb.async_resumes);
            for &(state_id, bb_resume, dest, child_task_ty, bb_after, rspan) in &resumes {
                let _ = state_id;
                pb.current = bb_resume;
                for &(l, s_off, m_off) in &saved_locals {
                    pb.emit(
                        l,
                        Op::TaskLoadLocal {
                            task: task_local,
                            scalar_off: s_off,
                            managed_off: m_off,
                        },
                        rspan,
                    );
                }
                let child = pb.local(child_task_ty);
                pb.emit(child, Op::TaskChild(task_local), rspan);
                let st = pb.local(Type::Int);
                pb.emit(st, Op::TaskPollChild(child), rspan);
                let one = pb.local(Type::Int);
                pb.emit(one, Op::Int(1), rspan);
                let is_ready = pb.local(Type::Bool);
                pb.emit(is_ready, Op::Binary(Kind::Eq, st, one), rspan);
                let bb_ready = pb.new_block();
                let bb_not_ready = pb.new_block();
                pb.end(Exit::Branch(is_ready, bb_ready, bb_not_ready));

                pb.current = bb_ready;
                pb.emit(dest, Op::TaskTakeResult(child), rspan);
                pb.end(Exit::Jump(bb_after));

                pb.current = bb_not_ready;
                let two = pb.local(Type::Int);
                pb.emit(two, Op::Int(2), rspan);
                let is_cancel = pb.local(Type::Bool);
                pb.emit(is_cancel, Op::Binary(Kind::Eq, st, two), rspan);
                let bb_cancel = pb.new_block();
                let bb_pending = pb.new_block();
                pb.end(Exit::Branch(is_cancel, bb_cancel, bb_pending));

                pb.current = bb_cancel;
                let cmsg = pb.local(Type::Str);
                pb.emit(
                    cmsg,
                    Op::Str("awaited task was cancelled".to_string()),
                    rspan,
                );
                pb.end(Exit::Fail(cmsg, rspan));

                pb.current = bb_pending;
                let zero = pb.local(Type::Int);
                pb.emit(zero, Op::Int(0), rspan);
                pb.end(Exit::Return(Some(zero)));
            }

            // Populate block 0: state-machine dispatcher.
            pb.current = 0;
            let cur_state = pb.local(Type::Int);
            pb.emit(cur_state, Op::TaskState(task_local), *name);
            let zero_s = pb.local(Type::Int);
            pb.emit(zero_s, Op::Int(0), *name);
            let is_init = pb.local(Type::Bool);
            pb.emit(is_init, Op::Binary(Kind::Eq, cur_state, zero_s), *name);
            let mut next_check = pb.new_block();
            pb.end(Exit::Branch(is_init, bb_start, next_check));
            for &(state_id, bb_resume, ..) in &resumes {
                pb.current = next_check;
                let k = pb.local(Type::Int);
                pb.emit(k, Op::Int(state_id as i64), *name);
                let eq = pb.local(Type::Bool);
                pb.emit(eq, Op::Binary(Kind::Eq, cur_state, k), *name);
                let fall = pb.new_block();
                pb.end(Exit::Branch(eq, bb_resume, fall));
                next_check = fall;
            }
            pb.current = next_check;
            let done_code = pb.local(Type::Int);
            let neg_two = pb.local(Type::Int);
            pb.emit(neg_two, Op::Int(-2), *name);
            let is_done = pb.local(Type::Bool);
            pb.emit(is_done, Op::Binary(Kind::Eq, cur_state, neg_two), *name);
            let bb_ret_ready = pb.new_block();
            let bb_ret_cancel = pb.new_block();
            pb.end(Exit::Branch(is_done, bb_ret_ready, bb_ret_cancel));
            pb.current = bb_ret_ready;
            pb.emit(done_code, Op::Int(1), *name);
            pb.end(Exit::Return(Some(done_code)));
            pb.current = bb_ret_cancel;
            let cancel_code = pb.local(Type::Int);
            pb.emit(cancel_code, Op::Int(2), *name);
            pb.end(Exit::Return(Some(cancel_code)));

            extra_poll_fns.push(pb.function);

            // Build the constructor function `f(params...) -> Task<R>`.
            let mut ctor_locals = param_tys;
            let ctor_args: Vec<Local> = (0..arity).collect();
            let ctor_dest = ctor_locals.len();
            ctor_locals.push(result);
            let mut ctor_block = Block::default();
            ctor_block.instructions.push(Instruction {
                dest: ctor_dest,
                op: Op::TaskNew {
                    poll_fn: poll_fn_idx,
                    frame_s,
                    frame_m,
                    res_s,
                    res_m,
                    args: ctor_args,
                },
                span: *name,
            });
            ctor_block.exit = Some(Exit::Return(Some(ctor_dest)));
            functions.push(Function {
                is_closure,
                is_async_poll: false,
                arity,
                result,
                locals: ctor_locals,
                blocks: vec![ctor_block],
            });
            continue;
        }
        let mut b = Builder {
            text,
            ast,
            facts,
            indices: &mut indices,
            pending: Vec::new(),
            loops: Vec::new(),
            cleanup_words: 0,
            current: 0,
            mono_base,
            mono_spec,
            async_result: None,
            async_propagate_slot: None,
            async_resumes: Vec::new(),
            function: Function {
                is_closure,
                is_async_poll: false,
                arity,
                result,
                locals: Vec::new(),
                blocks: vec![Block::default()],
            },
        };
        if is_closure {
            b.local(Type::Str);
        }
        for &param in params {
            let slot = b.local(b.ty(param).map_err(invalid)?);
            b.indices[param] = Some(slot);
        }
        // The first non-parameter local in a Result function is its return
        // storage. Only mutually exclusive return edges write this range.
        if matches!(result, Type::Result(_)) {
            b.local(result);
        }
        if is_closure {
            b.load_captures(captures, 0, *name).map_err(invalid)?;
        }
        let fallthrough = b.statements(*body);
        for (cap, old) in old_indices {
            b.indices[cap] = old;
        }
        if b.cleanup_words > MAX_BRANCH_CLEARS {
            return Err(CLEAR_LIMIT);
        }
        if fallthrough.map_err(invalid)? {
            b.end(Exit::Return(None));
        }
        functions.push(b.function);
    }
    functions.extend(extra_poll_fns);
    Ok(Program {
        sources: ast
            .files
            .iter()
            .map(|f| (f.base, crate::escape(&f.path)))
            .collect(),
        layouts: facts.layouts.clone(),
        functions,
        entry: entry.ok_or_else(|| invalid("missing main"))?,
        async_entry,
    })
}

struct LoopTarget {
    continue_block: Option<BlockId>,
    break_block: Option<BlockId>,
    pending_mark: usize,
}

struct Builder<'a> {
    text: &'a str,
    ast: &'a Ast,
    facts: &'a Semantics,
    // Declarations have unique IDs throughout a checked file.
    indices: &'a mut [Option<usize>],
    pending: Vec<Local>,
    loops: Vec<LoopTarget>,
    cleanup_words: usize,
    current: BlockId,
    mono_base: usize,
    mono_spec: Option<usize>,
    async_result: Option<Type>,
    async_propagate_slot: Option<Local>,
    async_resumes: Vec<(usize, BlockId, Local, Type, BlockId, Span)>,
    function: Function,
}

impl Builder<'_> {
    fn cell_type(&self, decl: NodeId) -> Option<Type> {
        self.facts
            .capture_cells
            .get(&(decl, self.mono_spec))
            .copied()
    }

    fn load_captures(
        &mut self,
        captures: &[NodeId],
        env: Local,
        span: Span,
    ) -> Result<(), &'static str> {
        let mut scalar_off = 0;
        let mut managed_off = 0;
        for &decl in captures {
            let ty = self.cell_type(decl).unwrap_or(self.ty(decl)?);
            let slot = self.local(ty);
            self.indices[decl] = Some(slot);
            self.emit(
                slot,
                Op::ClosureLoad {
                    env,
                    scalar_off,
                    managed_off,
                },
                span,
            );
            let [s, m] = ty.width(&self.facts.layouts);
            scalar_off += s;
            managed_off += m;
        }
        Ok(())
    }

    fn bind_local(&mut self, decl: NodeId, value: Local) {
        self.indices[decl] = Some(if let Some(ty) = self.cell_type(decl) {
            let cell = self.local(ty);
            self.emit(cell, Op::ArrayNew(vec![value]), self.ast.nodes[decl].span);
            cell
        } else {
            value
        });
    }

    fn cell_for_use(&self, id: NodeId) -> Option<Local> {
        let Symbol::Declaration(decl) = self.facts.resolutions[id]? else {
            return None;
        };
        self.cell_type(decl)?;
        self.indices[decl]
    }

    fn read_binding(&mut self, id: NodeId) -> Result<Local, &'static str> {
        let slot = self.resolve(id)?;
        if let Some(cell) = self.cell_for_use(id) {
            let Type::Array(layout, 1) = self.function.locals[cell] else {
                return Err("invalid capture cell");
            };
            let span = self.ast.nodes[id].span;
            let zero = self.local(Type::Int);
            self.emit(zero, Op::Int(0), span);
            let value = self.local(self.facts.layouts[layout].fields[0].ty);
            self.emit(value, Op::ListGet(cell, zero), span);
            return Ok(value);
        }
        Ok(self.snapshot(id, slot))
    }

    fn ty(&self, id: NodeId) -> Result<Type, &'static str> {
        if let Some(spec) = self.mono_spec
            && let Some(&Some(t)) = self.facts.mono_instances[spec].body_types.get(id)
        {
            return Ok(t);
        }
        self.facts.types[id].ok_or("missing expression type")
    }
    fn enum_tag(&self, id: NodeId) -> Option<usize> {
        if let Some(spec) = self.mono_spec
            && let Some(&t) = self.facts.mono_instances[spec].mono_enum_tags.get(&id)
        {
            return Some(t);
        }
        self.facts.enum_tags.get(&id).copied()
    }
    fn projection(&self, id: NodeId) -> Option<usize> {
        if let Some(spec) = self.mono_spec
            && let Some(&p) = self.facts.mono_instances[spec].mono_projections.get(&id)
        {
            return Some(p);
        }
        self.facts.projections.get(&id).copied()
    }
    fn mono_target(&self, id: NodeId) -> Option<usize> {
        if let Some(spec) = self.mono_spec {
            self.facts.mono_instances[spec]
                .call_targets
                .get(&id)
                .copied()
        } else {
            self.facts.mono_calls.get(&id).copied()
        }
    }
    fn method_call(&self, id: NodeId) -> Option<NodeId> {
        if let Some(spec) = self.mono_spec
            && let Some(&m) = self.facts.mono_instances[spec].mono_method_calls.get(&id)
        {
            return Some(m);
        }
        self.facts.method_calls.get(&id).copied()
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
                Syntax::LetElse {
                    variant,
                    value,
                    else_block,
                    ..
                } => {
                    let Some(src) = self.expr(*value)? else {
                        return Ok(false);
                    };
                    let tag = self.local(Type::Bool);
                    self.emit(tag, Op::Tag(src), node.span);
                    let ok_blk = self.new_block();
                    let else_blk = self.new_block();
                    let vname = &self.text[variant.start..variant.end];
                    // Option: tag==1 is Some, tag==0 is None.
                    // Result: tag==0 is Ok, tag==1 is Err.
                    let (t_blk, f_blk) = if vname == "Ok" {
                        (else_blk, ok_blk)
                    } else {
                        (ok_blk, else_blk)
                    };
                    self.end(Exit::Branch(tag, t_blk, f_blk));

                    self.current = else_blk;
                    let _ = self.statements(*else_block)?;

                    self.current = ok_blk;
                    let bound = self.local(self.ty(s)?);
                    let op = match vname {
                        "Some" => Op::Payload(src),
                        "Ok" => Op::ResultPayload {
                            source: src,
                            error: false,
                        },
                        _ => Op::ResultPayload {
                            source: src,
                            error: true,
                        },
                    };
                    self.emit(bound, op, node.span);
                    self.indices[s] = Some(bound);
                }
                Syntax::Binding { value, .. } => {
                    let Some(src) = self.expr(*value)? else {
                        return Ok(false);
                    };
                    let slot = self.local(self.ty(s)?);
                    self.emit(slot, Op::Copy(src), node.span);
                    self.bind_local(s, slot);
                }
                Syntax::TupleDestructure {
                    bindings, value, ..
                } => {
                    let Some(src) = self.expr(*value)? else {
                        return Ok(false);
                    };
                    for (idx, &bid) in bindings.iter().enumerate() {
                        let slot = self.local(self.ty(bid)?);
                        self.emit(slot, Op::Project(src, idx), ast.nodes[bid].span);
                        self.bind_local(bid, slot);
                    }
                }
                Syntax::Assignment { op, value, .. } => {
                    let dest = if self.cell_for_use(s).is_some() {
                        self.read_binding(s)?
                    } else {
                        self.resolve(s)?
                    };
                    let lhs = if op.kind != Kind::Assign {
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
                    } else {
                        match op.kind {
                            Kind::Assign => Op::Copy(rhs),
                            Kind::AddAssign => Op::Binary(Kind::Plus, lhs, rhs),
                            Kind::SubAssign => Op::Binary(Kind::Minus, lhs, rhs),
                            Kind::MulAssign => Op::Binary(Kind::Star, lhs, rhs),
                            Kind::DivAssign => Op::Binary(Kind::Slash, lhs, rhs),
                            _ => return Err("invalid assignment operator"),
                        }
                    };
                    self.emit(dest, operation, op.span);
                    if let Some(cell) = self.cell_for_use(s) {
                        let zero = self.local(Type::Int);
                        self.emit(zero, Op::Int(0), op.span);
                        let unit = self.local(Type::Unit);
                        self.emit(unit, Op::ListSet(cell, zero, dest), op.span);
                    }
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
                Syntax::While { condition, body } => {
                    let header = self.new_block();
                    let body_block = self.new_block();
                    let exit = self.new_block();
                    self.end(Exit::Jump(header));
                    self.current = header;
                    let Some(test) = self.expr(*condition)? else {
                        return Ok(false);
                    };
                    self.end(Exit::Branch(test, body_block, exit));
                    self.current = body_block;
                    self.loops.push(LoopTarget {
                        continue_block: Some(header),
                        break_block: Some(exit),
                        pending_mark: self.pending.len(),
                    });
                    let falls = self.statements(*body)?;
                    self.loops.pop();
                    if falls {
                        self.end(Exit::Jump(header));
                    }
                    self.current = exit;
                }
                Syntax::Loop { body } => {
                    let header = self.new_block();
                    self.end(Exit::Jump(header));
                    self.current = header;
                    self.loops.push(LoopTarget {
                        continue_block: Some(header),
                        break_block: None,
                        pending_mark: self.pending.len(),
                    });
                    let falls = self.statements(*body)?;
                    let target = self.loops.pop().ok_or("missing loop target")?;
                    if falls {
                        self.end(Exit::Jump(header));
                    }
                    if let Some(exit) = target.break_block {
                        self.current = exit;
                    } else {
                        return Ok(false);
                    }
                }
                Syntax::For {
                    start,
                    end,
                    inclusive,
                    body,
                    ..
                } => {
                    let span = node.span;
                    let Some(start_val) = self.expr(*start)? else {
                        return Ok(false);
                    };
                    let Some(end_val) = self.expr(*end)? else {
                        return Ok(false);
                    };
                    let cur = self.local(Type::Int);
                    self.emit(cur, Op::Copy(start_val), span);
                    let limit = self.local(Type::Int);
                    self.emit(limit, Op::Copy(end_val), span);
                    let one = self.local(Type::Int);
                    self.emit(one, Op::Int(1), span);
                    let iter_var = self.local(Type::Int);
                    self.indices[s] = Some(iter_var);

                    let header = self.new_block();
                    let body_block = self.new_block();
                    let exit = self.new_block();
                    self.end(Exit::Jump(header));

                    self.current = header;
                    let cond = self.local(Type::Bool);
                    let cmp = if *inclusive { Kind::Le } else { Kind::Lt };
                    self.emit(cond, Op::Binary(cmp, cur, limit), span);
                    self.end(Exit::Branch(cond, body_block, exit));

                    self.current = body_block;
                    self.emit(iter_var, Op::Copy(cur), span);
                    self.loops.push(LoopTarget {
                        continue_block: None,
                        break_block: Some(exit),
                        pending_mark: self.pending.len(),
                    });
                    let falls = self.statements(*body)?;
                    let mut target = self.loops.pop().ok_or("missing loop target")?;
                    if falls {
                        let latch = *target
                            .continue_block
                            .get_or_insert_with(|| self.new_block());
                        self.end(Exit::Jump(latch));
                    }

                    if let Some(latch) = target.continue_block {
                        self.current = latch;
                        if *inclusive {
                            let at_end = self.local(Type::Bool);
                            self.emit(at_end, Op::Binary(Kind::Eq, cur, limit), span);
                            let inc_block = self.new_block();
                            self.end(Exit::Branch(at_end, exit, inc_block));
                            self.current = inc_block;
                        }
                        self.emit(cur, Op::Binary(Kind::Plus, cur, one), span);
                        self.end(Exit::Jump(header));
                    }

                    self.current = exit;
                }
                Syntax::ForIn { iterable, body, .. } => {
                    let span = node.span;
                    let Some(list_val) = self.expr(*iterable)? else {
                        return Ok(false);
                    };
                    let elem_ty = self.ty(s)?;
                    let cur = self.local(Type::Int);
                    self.emit(cur, Op::Int(0), span);
                    let one = self.local(Type::Int);
                    self.emit(one, Op::Int(1), span);
                    let limit = self.local(Type::Int);
                    self.emit(limit, Op::ListLen(list_val), span);
                    let iter_var = self.local(elem_ty);
                    self.indices[s] = Some(iter_var);

                    let header = self.new_block();
                    let body_block = self.new_block();
                    let exit = self.new_block();
                    self.end(Exit::Jump(header));

                    self.current = header;
                    let cond = self.local(Type::Bool);
                    self.emit(cond, Op::Binary(Kind::Lt, cur, limit), span);
                    self.end(Exit::Branch(cond, body_block, exit));

                    self.current = body_block;
                    self.emit(iter_var, Op::ListGet(list_val, cur), span);
                    self.loops.push(LoopTarget {
                        continue_block: None,
                        break_block: Some(exit),
                        pending_mark: self.pending.len(),
                    });
                    let falls = self.statements(*body)?;
                    let mut target = self.loops.pop().ok_or("missing loop target")?;
                    if falls {
                        let latch = *target
                            .continue_block
                            .get_or_insert_with(|| self.new_block());
                        self.end(Exit::Jump(latch));
                    }
                    if let Some(latch) = target.continue_block {
                        self.current = latch;
                        self.emit(cur, Op::Binary(Kind::Plus, cur, one), span);
                        self.end(Exit::Jump(header));
                    }
                    self.current = exit;
                }
                Syntax::IndexAssign { index, value, .. } => {
                    let list_local = self.read_binding(s)?;
                    let mark = self.pending.len();
                    self.retain(list_local);
                    let Some(idx_val) = self.expr(*index)? else {
                        self.pending.truncate(mark);
                        return Ok(false);
                    };
                    let Some(rhs) = self.expr(*value)? else {
                        self.pending.truncate(mark);
                        return Ok(false);
                    };
                    self.pending.truncate(mark);
                    let unit_dest = self.local(Type::Unit);
                    self.emit(unit_dest, Op::ListSet(list_local, idx_val, rhs), node.span);
                }
                Syntax::Break => {
                    let idx = self
                        .loops
                        .len()
                        .checked_sub(1)
                        .ok_or("break outside loop")?;
                    let mark = self.loops[idx].pending_mark;
                    let target = if let Some(b) = self.loops[idx].break_block {
                        b
                    } else {
                        let b = self.new_block();
                        self.loops[idx].break_block = Some(b);
                        b
                    };
                    self.release_pending_since(mark, node.span)?;
                    self.end(Exit::Jump(target));
                    return Ok(false);
                }
                Syntax::Continue => {
                    let idx = self
                        .loops
                        .len()
                        .checked_sub(1)
                        .ok_or("continue outside loop")?;
                    let mark = self.loops[idx].pending_mark;
                    let target = if let Some(b) = self.loops[idx].continue_block {
                        b
                    } else {
                        let b = self.new_block();
                        self.loops[idx].continue_block = Some(b);
                        b
                    };
                    self.release_pending_since(mark, node.span)?;
                    self.end(Exit::Jump(target));
                    return Ok(false);
                }
                _ => return Err("invalid statement"),
            }
        }
        Ok(true)
    }

    fn release_pending_since(&mut self, mark: usize, span: Span) -> Result<(), &'static str> {
        for i in (mark..self.pending.len()).rev() {
            let x = self.pending[i];
            self.cleanup_words += self.function.locals[x].width(&self.facts.layouts)[1];
            if self.cleanup_words > MAX_BRANCH_CLEARS {
                return Err("cleanup budget exhausted");
            }
            self.emit(x, Op::EndBorrow, span);
        }
        Ok(())
    }

    fn finish_return(&mut self, result: Option<Local>, span: Span) -> Result<(), &'static str> {
        self.release_pending_since(0, span)?;
        if self.async_result.is_some() {
            let u = self.local(Type::Unit);
            self.emit(
                u,
                Op::TaskComplete {
                    task: 0,
                    value: result,
                },
                span,
            );
            let ready = self.local(Type::Int);
            self.emit(ready, Op::Int(1), span);
            self.end(Exit::Return(Some(ready)));
        } else {
            self.end(Exit::Return(result));
        }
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
        if let Type::Enum(enum_idx) = self.function.locals[src] {
            return self.match_enum_expr(id, src, enum_idx, arms);
        }
        let span = self.ast.nodes[id].span;
        let (yes, no) = self.split_tag(src, span);
        let is_result = matches!(self.function.locals[src], Type::Result(_));
        let mut result = None;
        let mut tails = Vec::new();
        let mut targets = [no, yes];
        // A payload projection is valid only at entry to its tag branch.
        // Reuse the projected local when a guard falls through.
        let mut payloads = [None; 2];
        for &arm in arms {
            let Syntax::Arm {
                pattern,
                synthetic,
                guard,
                body,
                ..
            } = self.ast.nodes[arm].syntax
            else {
                return Err("invalid arm");
            };
            let pat = synthetic.unwrap_or(&self.text[pattern.start..pattern.end]);
            let one = matches!(pat, "Some" | "Err");
            self.current = targets[one as usize];
            if payloads[one as usize].is_none()
                && (is_result || one)
                && (guard.is_some() || self.ty(arm).is_ok())
            {
                let (ty, op) = match self.function.locals[src] {
                    Type::Result(i) => (
                        self.facts.layouts[i].fields[one as usize].ty,
                        Op::ResultPayload {
                            source: src,
                            error: one,
                        },
                    ),
                    Type::Option(i) => (self.facts.layouts[i].fields[0].ty, Op::Payload(src)),
                    _ => return Err("invalid match source"),
                };
                let value = self.local(ty);
                self.emit(value, op, self.ast.nodes[arm].span);
                payloads[one as usize] = Some(value);
            }
            self.indices[arm] = payloads[one as usize];
            if let Some(condition) = guard {
                let otherwise = self.new_block();
                targets[one as usize] = otherwise;
                self.match_guard(condition, otherwise)?;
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
            tails.push(self.current);
        }
        if result.is_some() {
            let join = self.new_block();
            for tail in tails {
                self.function.blocks[tail].exit = Some(Exit::Jump(join));
            }
            self.current = join;
        }
        Ok(result)
    }

    fn match_guard(&mut self, condition: NodeId, otherwise: BlockId) -> Result<(), &'static str> {
        let test = self.expr(condition)?.ok_or("diverging match guard")?;
        let body = self.new_block();
        self.end(Exit::Branch(test, body, otherwise));
        self.current = body;
        Ok(())
    }

    fn match_enum_expr(
        &mut self,
        id: NodeId,
        src: Local,
        enum_idx: usize,
        arms: &[NodeId],
    ) -> Result<Option<Local>, &'static str> {
        let ast = self.ast;
        let span = ast.nodes[id].span;
        let mark = self.pending.len();
        self.retain(src);
        let tag_val = self.local(Type::Int);
        self.emit(tag_val, Op::EnumTag(src), span);

        let result_ty = self.ty(id)?;
        let mut out: Option<Local> = None;
        let mut tails: Vec<BlockId> = Vec::new();

        for (i, &arm) in arms.iter().enumerate() {
            let Syntax::Arm {
                bindings,
                guard,
                body,
                ..
            } = &ast.nodes[arm].syntax
            else {
                return Err("expected arm");
            };
            let tag = self.enum_tag(arm);
            let is_last_exhaustive = i + 1 == arms.len();
            let next_block = if is_last_exhaustive {
                self.current
            } else {
                self.new_block()
            };
            if let Some(vtag) = tag
                && !is_last_exhaustive
            {
                let const_tag = self.local(Type::Int);
                self.emit(const_tag, Op::Int(vtag as i64), ast.nodes[arm].span);
                let cmp = self.local(Type::Bool);
                self.emit(
                    cmp,
                    Op::Binary(Kind::Eq, tag_val, const_tag),
                    ast.nodes[arm].span,
                );
                let yes = self.new_block();
                self.end(Exit::Branch(cmp, yes, next_block));
                self.current = yes;
            }
            if let Some(vtag) = tag {
                let arity = self.facts.enum_arities[&enum_idx][vtag];
                if arity == 1 {
                    let bid = bindings[0];
                    let slot = self.local(self.ty(bid)?);
                    self.emit(
                        slot,
                        Op::EnumPayload {
                            source: src,
                            tag: vtag,
                        },
                        ast.nodes[bid].span,
                    );
                    self.indices[bid] = Some(slot);
                } else if arity >= 2 {
                    let tup_ty = self.facts.layouts[enum_idx].fields[vtag].ty;
                    let tup = self.local(tup_ty);
                    self.emit(
                        tup,
                        Op::EnumPayload {
                            source: src,
                            tag: vtag,
                        },
                        ast.nodes[arm].span,
                    );
                    for (bi, &bid) in bindings.iter().enumerate() {
                        let slot = self.local(self.ty(bid)?);
                        self.emit(slot, Op::Project(tup, bi), ast.nodes[bid].span);
                        self.indices[bid] = Some(slot);
                    }
                }
            }
            if let Some(condition) = *guard {
                self.match_guard(condition, next_block)?;
            }
            let continued = if matches!(ast.nodes[*body].syntax, Syntax::Block(_)) {
                let c = self.statements(*body)?;
                if c {
                    let dst = *out.get_or_insert_with(|| self.local(result_ty));
                    self.emit(dst, Op::Unit, ast.nodes[*body].span);
                }
                c
            } else if let Some(val) = self.expr(*body)? {
                let dst = *out.get_or_insert_with(|| self.local(result_ty));
                self.emit(dst, Op::Copy(val), ast.nodes[*body].span);
                true
            } else {
                false
            };
            if continued {
                tails.push(self.current);
            }
            if !is_last_exhaustive {
                self.current = next_block;
            }
        }

        self.pending.truncate(mark);
        if !tails.is_empty() {
            let join = self.new_block();
            for t in tails {
                self.function.blocks[t].exit = Some(Exit::Jump(join));
            }
            self.current = join;
            Ok(out)
        } else {
            Ok(None)
        }
    }

    fn retain(&mut self, x: Local) {
        if self.function.locals[x].width(&self.facts.layouts)[1] != 0 {
            self.pending.push(x);
        }
    }

    // None means that all paths already returned. Do not allocate a dummy local.
    fn lower_await(
        &mut self,
        id: NodeId,
        child: Local,
        span: Span,
        mark: usize,
    ) -> Result<Option<Local>, &'static str> {
        let child_ty = self.function.locals[child];
        let inner_ty = self.ty(id)?;
        let dest = self.local(inner_ty);
        let state_id = self.async_resumes.len() + 1;

        // Fast path: poll child once inline.
        let st = self.local(Type::Int);
        self.emit(st, Op::TaskPollChild(child), span);
        let one = self.local(Type::Int);
        self.emit(one, Op::Int(1), span);
        let is_ready = self.local(Type::Bool);
        self.emit(is_ready, Op::Binary(Kind::Eq, st, one), span);
        let bb_ready = self.new_block();
        let bb_not_ready = self.new_block();
        let bb_after = self.new_block();
        self.end(Exit::Branch(is_ready, bb_ready, bb_not_ready));

        self.current = bb_ready;
        self.emit(dest, Op::TaskTakeResult(child), span);
        self.end(Exit::Jump(bb_after));

        self.current = bb_not_ready;
        let two = self.local(Type::Int);
        self.emit(two, Op::Int(2), span);
        let is_cancel = self.local(Type::Bool);
        self.emit(is_cancel, Op::Binary(Kind::Eq, st, two), span);
        let bb_cancel = self.new_block();
        let bb_suspend = self.new_block();
        self.end(Exit::Branch(is_cancel, bb_cancel, bb_suspend));

        self.current = bb_cancel;
        let cmsg = self.local(Type::Str);
        self.emit(
            cmsg,
            Op::Str("awaited task was cancelled".to_string()),
            span,
        );
        self.end(Exit::Fail(cmsg, span));

        self.current = bb_suspend;
        let u = self.local(Type::Unit);
        self.emit(
            u,
            Op::TaskSave {
                task: 0,
                state: state_id,
                child,
                locals: Vec::new(),
            },
            span,
        );
        let zero = self.local(Type::Int);
        self.emit(zero, Op::Int(0), span);
        self.end(Exit::Return(Some(zero)));

        let bb_resume = self.new_block();
        self.async_resumes
            .push((state_id, bb_resume, dest, child_ty, bb_after, span));
        self.current = bb_after;
        self.pending.truncate(mark);
        Ok(Some(dest))
    }

    fn expr(&mut self, id: NodeId) -> Result<Option<Local>, &'static str> {
        // Recursive control flow must not retain a full value-lowering frame
        // for every arm on the path to a leaf expression.
        match &self.ast.nodes[id].syntax {
            Syntax::Match { input, arms } => self.match_expr(id, *input, arms),
            Syntax::Group(inner) => self.expr(*inner),
            _ => self.value_expr(id),
        }
    }

    fn value_expr(&mut self, id: NodeId) -> Result<Option<Local>, &'static str> {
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
                let out = self.async_propagate_slot.unwrap_or(self.function.arity);
                self.emit(out, Op::Propagate(src), *question);
                self.finish_return(Some(out), *question)?;
                self.current = ok;
                span = *question;
                Op::ResultPayload {
                    source: src,
                    error: false,
                }
            }
            Syntax::IfExpr {
                condition,
                then_expr,
                else_expr,
            } => {
                let cond = operand!(*condition);
                let res_ty = self.ty(id)?;
                let dest = self.local(res_ty);
                let bb_then = self.new_block();
                let bb_else = self.new_block();
                let bb_join = self.new_block();
                self.end(Exit::Branch(cond, bb_then, bb_else));

                self.current = bb_then;
                let left_open = if let Some(v) = self.expr(*then_expr)? {
                    self.emit(dest, Op::Copy(v), span);
                    self.end(Exit::Jump(bb_join));
                    true
                } else {
                    false
                };

                self.current = bb_else;
                let right_open = if let Some(v) = self.expr(*else_expr)? {
                    self.emit(dest, Op::Copy(v), span);
                    self.end(Exit::Jump(bb_join));
                    true
                } else {
                    false
                };

                self.pending.truncate(mark);
                if !left_open && !right_open {
                    return Ok(None);
                }
                self.current = bb_join;
                return Ok(Some(dest));
            }
            Syntax::Await(operand) => {
                let child = operand!(*operand);
                return self.lower_await(id, child, span, mark);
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
            Syntax::Name if self.facts.resolutions[id] == Some(Symbol::NoneConstructor) => {
                Op::Option(None)
            }
            Syntax::Name
                if self.facts.resolutions[id] == Some(Symbol::MathConst(MathConst::Pi)) =>
            {
                Op::Float(std::f64::consts::PI.to_bits())
            }
            Syntax::Name if self.facts.resolutions[id] == Some(Symbol::MathConst(MathConst::E)) => {
                Op::Float(std::f64::consts::E.to_bits())
            }
            Syntax::Call { args, .. }
                if self.facts.resolutions[id] == Some(Symbol::SomeConstructor) =>
            {
                Op::Option(Some(operand!(args[0])))
            }
            Syntax::Name => {
                if let Some(Symbol::Declaration(target)) = self.facts.resolutions[id]
                    && matches!(self.ast.nodes[target].syntax, Syntax::Function { .. })
                {
                    let fn_idx = self.resolve(id)?;
                    Op::FnRef(fn_idx)
                } else if let Some(Symbol::Declaration(target)) = self.facts.resolutions[id]
                    && let Some(cv) = self.facts.const_values.get(&target)
                {
                    match cv {
                        crate::semantic::ConstValue::Int(v) => Op::Int(*v),
                        crate::semantic::ConstValue::Float(bits) => Op::Float(*bits),
                        crate::semantic::ConstValue::Bool(b) => Op::Bool(*b),
                        crate::semantic::ConstValue::Str(s) => Op::Str(s.clone()),
                    }
                } else {
                    return Ok(Some(self.read_binding(id)?));
                }
            }
            Syntax::Lambda { .. } => {
                let fn_idx = self.mono_base
                    + self.facts.mono_instances.len()
                    + self
                        .facts
                        .lambda_indices
                        .get(&(id, self.mono_spec))
                        .ok_or("missing lambda function index")?;
                let captures = self
                    .facts
                    .lambda_captures
                    .get(&id)
                    .map(Vec::as_slice)
                    .unwrap_or(&[]);
                if captures.is_empty() {
                    Op::FnRef(fn_idx)
                } else {
                    let mut cap_locals = Vec::with_capacity(captures.len());
                    for &cap_decl in captures {
                        let raw = self.indices[cap_decl].ok_or("missing captured local")?;
                        let v = self.snapshot(id, raw);
                        self.retain(v);
                        cap_locals.push(v);
                    }
                    Op::Closure(fn_idx, cap_locals)
                }
            }
            Syntax::Unit => Op::Unit,
            Syntax::Project { base, .. } | Syntax::TupleProject { base, .. } => {
                if let Some(vtag) = self.enum_tag(id) {
                    Op::Enum {
                        tag: vtag,
                        payload: None,
                    }
                } else {
                    Op::Project(
                        operand!(*base),
                        self.projection(id).ok_or("missing projection")?,
                    )
                }
            }
            Syntax::Tuple(elems) => {
                let mut values = Vec::with_capacity(elems.len());
                for &elem in elems {
                    let v = operand!(elem);
                    self.retain(v);
                    values.push(v);
                }
                Op::Construct(values)
            }
            Syntax::List(elems) => {
                let list_ty = self.ty(id)?;
                let mut values = Vec::with_capacity(elems.len());
                for &elem in elems {
                    let v = operand!(elem);
                    self.retain(v);
                    values.push(v);
                }
                self.pending.truncate(mark);
                let list_local = self.local(list_ty);
                if matches!(list_ty, Type::Array(..)) {
                    self.emit(list_local, Op::ArrayNew(values), span);
                    return Ok(Some(list_local));
                }
                self.emit(list_local, Op::ListNew, span);
                for v in values {
                    let u = self.local(Type::Unit);
                    self.emit(u, Op::ListPush(list_local, v), span);
                }
                return Ok(Some(list_local));
            }
            Syntax::Index { base, index } => {
                let base_val = operand!(*base);
                self.retain(base_val);
                let idx_val = operand!(*index);
                if self.function.locals[base_val] == Type::Bytes {
                    Op::StdCall(StdFn::BytesAt, vec![base_val, idx_val])
                } else {
                    Op::ListGet(base_val, idx_val)
                }
            }
            Syntax::MethodCall {
                receiver,
                name,
                args,
            } => {
                if let Some(mid) = self.method_call(id) {
                    let has_self = self
                        .facts
                        .method_has_self
                        .get(&mid)
                        .copied()
                        .unwrap_or(false);
                    let mut values = Vec::with_capacity(args.len() + usize::from(has_self));
                    if has_self {
                        let recv = operand!(*receiver);
                        self.retain(recv);
                        values.push(recv);
                    }
                    for &arg in args {
                        let v = operand!(arg);
                        self.retain(v);
                        values.push(v);
                    }
                    let fn_idx = self
                        .mono_target(id)
                        .map(|spec| self.mono_base + spec)
                        .or(self.indices[mid])
                        .ok_or("unresolved method")?;
                    Op::Call(fn_idx, values)
                } else if let Some(vtag) = self.enum_tag(id) {
                    let mut values = Vec::with_capacity(args.len());
                    for &arg in args {
                        let v = operand!(arg);
                        self.retain(v);
                        values.push(v);
                    }
                    let payload = if values.len() == 1 {
                        Some(values[0])
                    } else {
                        let Type::Enum(enum_idx) = self.ty(id)? else {
                            return Err("invalid enum constructor");
                        };
                        let tup_ty = self.facts.layouts[enum_idx].fields[vtag].ty;
                        let tup = self.local(tup_ty);
                        self.emit(tup, Op::Construct(values), span);
                        Some(tup)
                    };
                    Op::Enum { tag: vtag, payload }
                } else {
                    let recv = operand!(*receiver);
                    self.retain(recv);
                    let mut values = Vec::with_capacity(args.len());
                    for &arg in args {
                        let v = operand!(arg);
                        self.retain(v);
                        values.push(v);
                    }
                    let method = &self.text[name.start..name.end];
                    match self.function.locals[recv] {
                        Type::Task(_) => match method {
                            "cancel" => Op::TaskCancel(recv),
                            "is_done" => Op::TaskIsDone(recv),
                            _ => return Err("unknown Task method"),
                        },
                        Type::List(_) | Type::Array(..) => match method {
                            "push" => Op::ListPush(recv, values[0]),
                            "pop" => Op::ListPop(recv),
                            "insert" => Op::ListInsert(recv, values[0], values[1]),
                            "remove" => Op::ListRemove(recv, values[0]),
                            "clear" => Op::ListClear(recv),
                            "len" => Op::ListLen(recv),
                            "is_empty" => {
                                self.pending.truncate(mark);
                                let len_local = self.local(Type::Int);
                                self.emit(len_local, Op::ListLen(recv), span);
                                let zero = self.local(Type::Int);
                                self.emit(zero, Op::Int(0), span);
                                let res = self.local(Type::Bool);
                                self.emit(res, Op::Binary(Kind::Eq, len_local, zero), span);
                                return Ok(Some(res));
                            }
                            "get" => Op::ListGetOpt(recv, values[0]),
                            "contains" => Op::ListContains(recv, values[0]),
                            "join" => Op::ListJoin(recv, values[0]),
                            _ => return Err("unknown List method"),
                        },
                        Type::Bytes => match method {
                            "len" => Op::StdCall(StdFn::BytesLen, vec![recv]),
                            "is_empty" => {
                                self.pending.truncate(mark);
                                let len_local = self.local(Type::Int);
                                self.emit(
                                    len_local,
                                    Op::StdCall(StdFn::BytesLen, vec![recv]),
                                    span,
                                );
                                let zero = self.local(Type::Int);
                                self.emit(zero, Op::Int(0), span);
                                let res = self.local(Type::Bool);
                                self.emit(res, Op::Binary(Kind::Eq, len_local, zero), span);
                                return Ok(Some(res));
                            }
                            "get" => Op::StdCall(StdFn::BytesGetOpt, vec![recv, values[0]]),
                            "slice" => {
                                Op::StdCall(StdFn::BytesSlice, vec![recv, values[0], values[1]])
                            }
                            "concat" => Op::Binary(Kind::Plus, recv, values[0]),
                            "to_utf8" => Op::StdCall(StdFn::BytesToUtf8, vec![recv]),
                            "to_list" => Op::StdCall(StdFn::BytesToList, vec![recv]),
                            _ => return Err("unknown Bytes method"),
                        },
                        Type::Str => match method {
                            "len" => Op::StrLen(recv),
                            "byte_len" => Op::StrByteLen(recv),
                            "to_bytes" => Op::StdCall(StdFn::BytesFromStr, vec![recv]),
                            "is_empty" => {
                                self.pending.truncate(mark);
                                let len_local = self.local(Type::Int);
                                self.emit(len_local, Op::StrByteLen(recv), span);
                                let zero = self.local(Type::Int);
                                self.emit(zero, Op::Int(0), span);
                                let res = self.local(Type::Bool);
                                self.emit(res, Op::Binary(Kind::Eq, len_local, zero), span);
                                return Ok(Some(res));
                            }
                            "contains" => Op::StrContains(recv, values[0]),
                            "starts_with" => Op::StrStartsWith(recv, values[0]),
                            "ends_with" => Op::StrEndsWith(recv, values[0]),
                            "trim" => Op::StrTrim(recv),
                            "trim_start" => Op::StrTrimStart(recv),
                            "trim_end" => Op::StrTrimEnd(recv),
                            "to_upper" => Op::StrToUpper(recv),
                            "to_lower" => Op::StrToLower(recv),
                            "split" => Op::StrSplit(recv, values[0]),
                            "replace" => Op::StrReplace(recv, values[0], values[1]),
                            "repeat" => Op::StrRepeat(recv, values[0]),
                            "find" => Op::StrFind(recv, values[0]),
                            "substring" => Op::StrSubstring(recv, values[0], values[1]),
                            _ => return Err("unknown str method"),
                        },
                        Type::Map(_) => match method {
                            "insert" => Op::MapInsert(recv, values[0], Some(values[1])),
                            "get" => Op::MapGet(recv, values[0]),
                            "remove" => Op::MapRemove(recv, values[0]),
                            "contains" => Op::MapContains(recv, values[0]),
                            "len" => Op::MapLen(recv),
                            "is_empty" => {
                                self.pending.truncate(mark);
                                let len_local = self.local(Type::Int);
                                self.emit(len_local, Op::MapLen(recv), span);
                                let zero = self.local(Type::Int);
                                self.emit(zero, Op::Int(0), span);
                                let res = self.local(Type::Bool);
                                self.emit(res, Op::Binary(Kind::Eq, len_local, zero), span);
                                return Ok(Some(res));
                            }
                            "clear" => Op::MapClear(recv),
                            "keys" => Op::MapKeys(recv),
                            _ => return Err("unknown Map method"),
                        },
                        Type::Set(_) => match method {
                            "insert" => Op::MapInsert(recv, values[0], None),
                            "remove" => Op::MapRemove(recv, values[0]),
                            "contains" => Op::MapContains(recv, values[0]),
                            "len" => Op::MapLen(recv),
                            "is_empty" => {
                                self.pending.truncate(mark);
                                let len_local = self.local(Type::Int);
                                self.emit(len_local, Op::MapLen(recv), span);
                                let zero = self.local(Type::Int);
                                self.emit(zero, Op::Int(0), span);
                                let res = self.local(Type::Bool);
                                self.emit(res, Op::Binary(Kind::Eq, len_local, zero), span);
                                return Ok(Some(res));
                            }
                            "clear" => Op::MapClear(recv),
                            "to_list" => Op::MapKeys(recv),
                            _ => return Err("unknown Set method"),
                        },
                        _ => return Err("unsupported method receiver"),
                    }
                }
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
            Syntax::Float => Op::Float(
                self.text[span.start..span.end]
                    .parse::<f64>()
                    .map_err(|_| "unrepresentable float")?
                    .to_bits(),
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
            Syntax::FString(parts) => {
                let mut expr_values = Vec::new();
                for part in parts {
                    if let crate::parser::FPart::Expr(expr_id) = part {
                        let value = operand!(*expr_id);
                        self.retain(value);
                        expr_values.push(value);
                    }
                }
                self.pending.truncate(mark);
                let mut acc: Option<Local> = None;
                let mut val_iter = expr_values.into_iter();
                for part in parts {
                    let piece = match part {
                        crate::parser::FPart::Literal(s) => {
                            let local = self.local(Type::Str);
                            self.emit(local, Op::Str(s.clone()), span);
                            local
                        }
                        crate::parser::FPart::Expr(_) => {
                            let val = val_iter.next().ok_or("missing f-string expression")?;
                            if self.function.locals[val] == Type::Str {
                                val
                            } else {
                                let local = self.local(Type::Str);
                                self.emit(local, Op::ToStr(val), span);
                                local
                            }
                        }
                    };
                    acc = Some(match acc {
                        None => piece,
                        Some(prev) => {
                            let next = self.local(Type::Str);
                            self.emit(next, Op::Binary(Kind::Plus, prev, piece), span);
                            next
                        }
                    });
                }
                let result = match acc {
                    Some(local) => local,
                    None => {
                        let empty = self.local(Type::Str);
                        self.emit(empty, Op::Str(String::new()), span);
                        empty
                    }
                };
                return Ok(Some(result));
            }
            Syntax::Call { args, .. } if self.facts.resolutions[id] == Some(Symbol::Format) => {
                let template_span = self.ast.nodes[args[0]].span;
                let parts = crate::semantic::parse_format_template(
                    &self.text[template_span.start..template_span.end],
                )?;
                let mut values = Vec::with_capacity(args.len().saturating_sub(1));
                for &arg in &args[1..] {
                    let value = operand!(arg);
                    self.retain(value);
                    values.push(value);
                }
                self.pending.truncate(mark);
                let mut acc: Option<Local> = None;
                let mut val_iter = values.into_iter();
                for part in parts {
                    let piece = match part {
                        crate::semantic::FormatPart::Literal(s) => {
                            let local = self.local(Type::Str);
                            self.emit(local, Op::Str(s), span);
                            local
                        }
                        crate::semantic::FormatPart::Placeholder => {
                            let val = val_iter.next().ok_or("missing format argument")?;
                            if self.function.locals[val] == Type::Str {
                                val
                            } else {
                                let local = self.local(Type::Str);
                                self.emit(local, Op::ToStr(val), span);
                                local
                            }
                        }
                    };
                    acc = Some(match acc {
                        None => piece,
                        Some(prev) => {
                            let next = self.local(Type::Str);
                            self.emit(next, Op::Binary(Kind::Plus, prev, piece), span);
                            next
                        }
                    });
                }
                let result = match acc {
                    Some(local) => local,
                    None => {
                        let empty = self.local(Type::Str);
                        self.emit(empty, Op::Str(String::new()), span);
                        empty
                    }
                };
                return Ok(Some(result));
            }
            Syntax::Call { args, .. }
                if matches!(
                    self.facts.resolutions[id],
                    Some(Symbol::Expect | Symbol::UnwrapOr)
                ) =>
            {
                let is_expect = self.facts.resolutions[id] == Some(Symbol::Expect);
                let src = operand!(args[0]);
                self.retain(src);
                let second = operand!(args[1]);
                self.pending.truncate(mark);
                let is_result = matches!(self.function.locals[src], Type::Result(_));
                let (one, zero) = self.split_tag(src, span);
                let (ok_block, fail_block) = if is_result { (zero, one) } else { (one, zero) };
                let ty = self.ty(id)?;
                let dest = self.local(ty);
                let join = self.new_block();

                self.current = ok_block;
                let extracted = self.local(ty);
                let extract_op = if is_result {
                    Op::ResultPayload {
                        source: src,
                        error: false,
                    }
                } else {
                    Op::Payload(src)
                };
                self.emit(extracted, extract_op, span);
                self.emit(dest, Op::Copy(extracted), span);
                self.end(Exit::Jump(join));

                self.current = fail_block;
                if is_expect {
                    self.end(Exit::Fail(second, span));
                } else {
                    self.emit(dest, Op::Copy(second), span);
                    self.end(Exit::Jump(join));
                }

                self.current = join;
                return Ok(Some(dest));
            }
            Syntax::Call { name, .. }
                if matches!(&self.text[name.start..name.end], "Map" | "Set") =>
            {
                Op::MapNew
            }
            Syntax::Call { args, .. } => {
                let mut values = Vec::with_capacity(args.len());
                for &arg in args {
                    let value = operand!(arg);
                    self.retain(value);
                    values.push(value);
                }
                let mono_target = self.mono_target(id);
                if let Some(spec_idx) = mono_target {
                    Op::Call(self.mono_base + spec_idx, values)
                } else {
                    match self.facts.resolutions[id] {
                        Some(Symbol::Print) => Op::Print(values[0]),
                        Some(Symbol::Write) => Op::Write(values[0]),
                        Some(Symbol::Flush) => Op::Flush,
                        Some(Symbol::ReadLine) => Op::ReadLine,
                        Some(Symbol::Input) => Op::Input(values.first().copied()),
                        Some(Symbol::StrConvert) => {
                            if self.function.locals[values[0]] == Type::Str {
                                Op::Copy(values[0])
                            } else {
                                Op::ToStr(values[0])
                            }
                        }
                        Some(Symbol::IntConvert) => {
                            if self.function.locals[values[0]] == Type::Float {
                                Op::FloatToInt(values[0])
                            } else {
                                Op::ParseInt(values[0])
                            }
                        }
                        Some(Symbol::FloatConvert) => match self.function.locals[values[0]] {
                            Type::Int => Op::IntToFloat(values[0]),
                            Type::Float => Op::Copy(values[0]),
                            _ => Op::ParseFloat(values[0]),
                        },
                        Some(Symbol::ToInt) => Op::ToInt(values[0]),
                        Some(Symbol::ToFloat) => Op::ToFloat(values[0]),
                        Some(Symbol::MathFn(op)) => match op {
                            MathFn::Min | MathFn::Max | MathFn::Pow => {
                                Op::MathBinary(op, values[0], values[1])
                            }
                            _ => Op::MathUnary(op, values[0]),
                        },
                        Some(Symbol::StdFn(op)) => Op::StdCall(op, values),
                        Some(Symbol::Declaration(target))
                            if !matches!(
                                self.ast.nodes[target].syntax,
                                Syntax::Function { .. }
                            ) =>
                        {
                            let callee = self.read_binding(id)?;
                            self.retain(callee);
                            Op::CallIndirect(callee, values)
                        }
                        _ => Op::Call(self.resolve(id)?, values),
                    }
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
        if main.arity != 0
            || (!self.async_entry && main.result != Type::Unit)
            || (self.async_entry
                && !matches!(main.result, Type::Task(ti) if self.layouts[ti].fields[0].ty == Type::Unit))
        {
            return Err(invalid("invalid entry signature"));
        }
        if self.layouts.len() > crate::layout::MAX_LAYOUTS {
            return Err(CompileError::Limit("canonical type limit exceeded"));
        }
        let mut applications = std::collections::BTreeSet::new();
        for layout in &self.layouts {
            if layout.fields.iter().any(|f| matches!(f.ty, Type::Param(_))) {
                continue;
            }
            if layout.kind == LayoutKind::Fn {
                if layout.fields.is_empty() || layout.width != [1, 1] || layout.depth != 1 {
                    return Err(invalid("invalid function type layout"));
                }
                continue;
            }
            if matches!(
                layout.kind,
                LayoutKind::List | LayoutKind::Map | LayoutKind::Set | LayoutKind::Task
            ) {
                let want = if layout.kind == LayoutKind::Map { 2 } else { 1 };
                if layout.fields.len() != want || layout.width != [0, 1] || layout.depth != 1 {
                    return Err(invalid("invalid collection layout"));
                }
                continue;
            }
            let tagged = matches!(
                layout.kind,
                LayoutKind::Option | LayoutKind::Result | LayoutKind::Enum
            );
            if matches!(layout.kind, LayoutKind::Option | LayoutKind::Result) {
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
                        Type::Struct(_)
                        | Type::Enum(_)
                        | Type::Tuple(_)
                        | Type::Option(_)
                        | Type::Result(_)
                        | Type::Fn(_) => 2,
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
        let n_blocks = self.blocks.len();
        let mut incoming: Vec<Option<Vec<bool>>> = vec![None; n_blocks];
        let mut entry = vec![false; self.locals.len()];
        entry[..self.arity].fill(true);
        incoming[0] = Some(entry);
        let scratch = matches!(self.result, Type::Result(_)).then_some(self.arity);
        if let Some(x) = scratch
            && self.locals.get(x) != Some(&self.result)
        {
            return Err("missing Result return storage");
        }

        // Fixed-point definite initialization and unique tag-guard computation.
        let mut pred_count = vec![0usize; n_blocks];
        let mut guards = vec![None; n_blocks];
        for block in &self.blocks {
            match block.exit.ok_or("missing terminator")? {
                Exit::Jump(to) => {
                    if to == 0 || to >= n_blocks {
                        return Err("invalid control flow edge");
                    }
                    pred_count[to] += 1;
                }
                Exit::Branch(test, yes, no) => {
                    if yes == 0 || yes >= n_blocks || no == 0 || no >= n_blocks {
                        return Err("invalid control flow edge");
                    }
                    pred_count[yes] += 1;
                    pred_count[no] += 1;
                    let guard = match block.instructions.last() {
                        Some(Instruction {
                            dest,
                            op: Op::Tag(x),
                            ..
                        }) if *dest == test => Some(*x),
                        _ => None,
                    };
                    if let Some(x) = guard {
                        guards[yes] = Some((x, true));
                        guards[no] = Some((x, false));
                    }
                }
                Exit::Return(_) | Exit::Fail(_, _) => {}
            }
        }
        for (i, &count) in pred_count.iter().enumerate() {
            if count != 1 {
                guards[i] = None;
            }
        }

        let mut changed = true;
        while changed {
            changed = false;
            for i in 0..n_blocks {
                let Some(mut init) = incoming[i].clone() else {
                    continue;
                };
                for inst in &self.blocks[i].instructions {
                    if inst.dest < init.len() {
                        init[inst.dest] = true;
                    }
                }
                let targets: [Option<usize>; 2] = match self.blocks[i].exit.unwrap() {
                    Exit::Jump(to) => [Some(to), None],
                    Exit::Branch(_, yes, no) => [Some(yes), Some(no)],
                    Exit::Return(_) | Exit::Fail(_, _) => [None, None],
                };
                for target in targets.into_iter().flatten() {
                    if let Some(existing) = &mut incoming[target] {
                        for (a, &b) in existing.iter_mut().zip(&init) {
                            if *a && !b {
                                *a = false;
                                changed = true;
                            }
                        }
                    } else {
                        incoming[target] = Some(init.clone());
                        changed = true;
                    }
                }
            }
        }

        for (i, block) in self.blocks.iter().enumerate() {
            let mut init = incoming[i].clone().ok_or("unreachable block")?;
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
                    Op::EnumTag(x) if matches!(ty(*x)?, Type::Enum(_)) => Type::Int,
                    Op::Enum { tag, payload } => {
                        let Some(&Type::Enum(j)) = self.locals.get(inst.dest) else {
                            return Err("invalid Enum destination");
                        };
                        let Some(field) = layouts[j].fields.get(*tag) else {
                            return Err("invalid Enum tag");
                        };
                        match payload {
                            Some(p) if ty(*p)? == field.ty => Type::Enum(j),
                            None if field.ty == Type::Unit => Type::Enum(j),
                            _ => return Err("invalid Enum payload"),
                        }
                    }
                    Op::EnumPayload { source, tag } => {
                        let Type::Enum(j) = ty(*source)? else {
                            return Err("invalid Enum projection");
                        };
                        let Some(field) = layouts[j].fields.get(*tag) else {
                            return Err("invalid Enum tag");
                        };
                        field.ty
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
                            && (scratch == Some(inst.dest) || self.is_async_poll) =>
                    {
                        let target_res = if self.is_async_poll {
                            let Type::Task(ti) = self.locals[0] else {
                                return Err("invalid async propagation");
                            };
                            layouts[ti].fields[0].ty
                        } else {
                            self.result
                        };
                        let (Type::Result(j), Type::Result(k)) = (ty(*x)?, target_res) else {
                            return Err("invalid propagation");
                        };
                        if layouts[j].fields[1].ty != layouts[k].fields[1].ty {
                            return Err("incompatible propagation error type");
                        }
                        target_res
                    }
                    Op::Payload(x) if position == 0 && guards[i] == Some((*x, true)) => {
                        let Type::Option(j) = ty(*x)? else {
                            return Err("invalid Option projection");
                        };
                        layouts[j].fields[0].ty
                    }
                    Op::Construct(values) => {
                        let Some(&(Type::Struct(i) | Type::Tuple(i))) = self.locals.get(inst.dest)
                        else {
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
                        self.locals[inst.dest]
                    }
                    Op::Project(x, j) => {
                        let (Type::Struct(i) | Type::Tuple(i)) = ty(*x)? else {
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
                    Op::Float(_) => Type::Float,
                    Op::Str(_) => Type::Str,
                    Op::Bool(_) => Type::Bool,
                    Op::Copy(x) => ty(*x)?,
                    Op::Print(x)
                        if matches!(ty(*x)?, Type::Str | Type::Int | Type::Float | Type::Bool) =>
                    {
                        Type::Unit
                    }
                    Op::Write(x)
                        if matches!(ty(*x)?, Type::Str | Type::Int | Type::Float | Type::Bool) =>
                    {
                        let Some(&Type::Result(j)) = self.locals.get(inst.dest) else {
                            return Err("invalid Write destination");
                        };
                        let fields = &layouts[j].fields;
                        if fields[0].ty != Type::Unit
                            || !matches!(fields[1].ty, Type::Struct(e) if layouts[e].builtin_name == Some("IoError"))
                        {
                            return Err("invalid Write destination");
                        }
                        Type::Result(j)
                    }
                    Op::Flush => {
                        let Some(&Type::Result(j)) = self.locals.get(inst.dest) else {
                            return Err("invalid Flush destination");
                        };
                        let fields = &layouts[j].fields;
                        if fields[0].ty != Type::Unit
                            || !matches!(fields[1].ty, Type::Struct(e) if layouts[e].builtin_name == Some("IoError"))
                        {
                            return Err("invalid Flush destination");
                        }
                        Type::Result(j)
                    }
                    Op::ReadLine => {
                        let Some(&Type::Result(j)) = self.locals.get(inst.dest) else {
                            return Err("invalid ReadLine destination");
                        };
                        let fields = &layouts[j].fields;
                        let ok_is_opt_str = matches!(
                            fields[0].ty,
                            Type::Option(opt) if layouts[opt].fields[0].ty == Type::Str
                        );
                        let err_is_io = matches!(
                            fields[1].ty,
                            Type::Struct(e) if layouts[e].builtin_name == Some("IoError")
                        );
                        if !ok_is_opt_str || !err_is_io {
                            return Err("invalid ReadLine destination");
                        }
                        Type::Result(j)
                    }
                    Op::Input(prompt) => {
                        if let Some(p) = prompt
                            && ty(*p)? != Type::Str
                        {
                            return Err("invalid Input prompt");
                        }
                        Type::Str
                    }
                    Op::ToStr(x) if matches!(ty(*x)?, Type::Int | Type::Float | Type::Bool) => {
                        Type::Str
                    }
                    Op::ToInt(x) if matches!(ty(*x)?, Type::Str | Type::Float) => Type::Int,
                    Op::IntToFloat(x) if ty(*x)? == Type::Int => Type::Float,
                    Op::ToFloat(x) if ty(*x)? == Type::Str => Type::Float,
                    Op::ParseFloat(x) if ty(*x)? == Type::Str => {
                        let Some(&Type::Result(j)) = self.locals.get(inst.dest) else {
                            return Err("invalid ParseFloat destination");
                        };
                        let fields = &layouts[j].fields;
                        if fields[0].ty != Type::Float
                            || !matches!(fields[1].ty, Type::Struct(e) if layouts[e].builtin_name == Some("ParseError"))
                        {
                            return Err("invalid ParseFloat destination");
                        }
                        Type::Result(j)
                    }
                    Op::FloatToInt(x) if ty(*x)? == Type::Float => {
                        let Some(&Type::Result(j)) = self.locals.get(inst.dest) else {
                            return Err("invalid FloatToInt destination");
                        };
                        let fields = &layouts[j].fields;
                        if fields[0].ty != Type::Int
                            || !matches!(fields[1].ty, Type::Struct(e) if layouts[e].builtin_name == Some("ParseError"))
                        {
                            return Err("invalid FloatToInt destination");
                        }
                        Type::Result(j)
                    }
                    Op::MathUnary(MathFn::Abs, x) if matches!(ty(*x)?, Type::Int | Type::Float) => {
                        ty(*x)?
                    }
                    Op::MathUnary(_, x) if ty(*x)? == Type::Float => Type::Float,
                    Op::MathBinary(MathFn::Min | MathFn::Max, a, b)
                        if ty(*a)? == ty(*b)? && matches!(ty(*a)?, Type::Int | Type::Float) =>
                    {
                        ty(*a)?
                    }
                    Op::MathBinary(MathFn::Pow, a, b)
                        if ty(*a)? == Type::Float && ty(*b)? == Type::Float =>
                    {
                        Type::Float
                    }
                    Op::ArrayNew(values) => {
                        let Some(&Type::Array(i, n)) = self.locals.get(inst.dest) else {
                            return Err("invalid Array destination");
                        };
                        if n != values.len()
                            || values.iter().any(|&v| ty(v) != Ok(layouts[i].fields[0].ty))
                        {
                            return Err("invalid Array initializer");
                        }
                        Type::Array(i, n)
                    }
                    Op::ListNew => {
                        let Some(&Type::List(i)) = self.locals.get(inst.dest) else {
                            return Err("invalid ListNew destination");
                        };
                        Type::List(i)
                    }
                    Op::MapNew => match self.locals.get(inst.dest) {
                        Some(&ty @ (Type::Map(_) | Type::Set(_))) => ty,
                        _ => return Err("invalid MapNew destination"),
                    },
                    Op::MapLen(x) if matches!(ty(*x)?, Type::Map(_) | Type::Set(_)) => Type::Int,
                    Op::MapClear(x) if matches!(ty(*x)?, Type::Map(_) | Type::Set(_)) => Type::Unit,
                    Op::MapContains(m, k) => match ty(*m)? {
                        Type::Map(i) | Type::Set(i) if ty(*k)? == layouts[i].fields[0].ty => {
                            Type::Bool
                        }
                        _ => return Err("invalid MapContains operand"),
                    },
                    Op::MapInsert(m, k, v) => match (ty(*m)?, v) {
                        (Type::Map(i), Some(val))
                            if ty(*k)? == layouts[i].fields[0].ty
                                && ty(*val)? == layouts[i].fields[1].ty =>
                        {
                            Type::Unit
                        }
                        (Type::Set(i), None) if ty(*k)? == layouts[i].fields[0].ty => Type::Bool,
                        _ => return Err("invalid MapInsert operand"),
                    },
                    Op::MapGet(m, k) => match ty(*m)? {
                        Type::Map(i) if ty(*k)? == layouts[i].fields[0].ty => {
                            let Some(&Type::Option(opt)) = self.locals.get(inst.dest) else {
                                return Err("invalid MapGet destination");
                            };
                            Type::Option(opt)
                        }
                        _ => return Err("invalid MapGet operand"),
                    },
                    Op::MapRemove(m, k) => match ty(*m)? {
                        Type::Map(i) if ty(*k)? == layouts[i].fields[0].ty => {
                            let Some(&Type::Option(opt)) = self.locals.get(inst.dest) else {
                                return Err("invalid MapRemove destination");
                            };
                            Type::Option(opt)
                        }
                        Type::Set(i) if ty(*k)? == layouts[i].fields[0].ty => Type::Bool,
                        _ => return Err("invalid MapRemove operand"),
                    },
                    Op::MapKeys(m) => match ty(*m)? {
                        Type::Map(_) | Type::Set(_) => {
                            let Some(&Type::List(li)) = self.locals.get(inst.dest) else {
                                return Err("invalid MapKeys destination");
                            };
                            Type::List(li)
                        }
                        _ => return Err("invalid MapKeys operand"),
                    },
                    Op::ListLen(x) if matches!(ty(*x)?, Type::List(_) | Type::Array(..)) => {
                        Type::Int
                    }
                    Op::ListClear(x) if matches!(ty(*x)?, Type::List(_)) => Type::Unit,
                    Op::ListRemove(x, _) | Op::ListInsert(x, _, _)
                        if matches!(ty(*x)?, Type::Array(..)) =>
                    {
                        return Err("cannot resize Array");
                    }
                    Op::ListGet(x, idx) | Op::ListRemove(x, idx) if ty(*idx)? == Type::Int => {
                        let (Type::List(i) | Type::Array(i, _)) = ty(*x)? else {
                            return Err("invalid List operand");
                        };
                        layouts[i].fields[0].ty
                    }
                    Op::ListGetOpt(x, idx) if ty(*idx)? == Type::Int => {
                        let (Type::List(i) | Type::Array(i, _)) = ty(*x)? else {
                            return Err("invalid List operand");
                        };
                        let Some(&Type::Option(opt)) = self.locals.get(inst.dest) else {
                            return Err("invalid ListGetOpt destination");
                        };
                        if layouts[opt].fields[0].ty != layouts[i].fields[0].ty {
                            return Err("mismatched ListGetOpt element type");
                        }
                        Type::Option(opt)
                    }
                    Op::ListPop(x) => {
                        let Type::List(i) = ty(*x)? else {
                            return Err("invalid List operand");
                        };
                        let Some(&Type::Option(opt)) = self.locals.get(inst.dest) else {
                            return Err("invalid ListPop destination");
                        };
                        if layouts[opt].fields[0].ty != layouts[i].fields[0].ty {
                            return Err("mismatched ListPop element type");
                        }
                        Type::Option(opt)
                    }
                    Op::ListSet(x, idx, val) | Op::ListInsert(x, idx, val)
                        if ty(*idx)? == Type::Int =>
                    {
                        let (Type::List(i) | Type::Array(i, _)) = ty(*x)? else {
                            return Err("invalid List operand");
                        };
                        if ty(*val)? != layouts[i].fields[0].ty {
                            return Err("mismatched List element type");
                        }
                        Type::Unit
                    }
                    Op::ListPush(x, val) => {
                        let Type::List(i) = ty(*x)? else {
                            return Err("invalid List operand");
                        };
                        if ty(*val)? != layouts[i].fields[0].ty {
                            return Err("mismatched List element type");
                        }
                        Type::Unit
                    }
                    Op::ListContains(x, val) => {
                        let (Type::List(i) | Type::Array(i, _)) = ty(*x)? else {
                            return Err("invalid List operand");
                        };
                        if ty(*val)? != layouts[i].fields[0].ty {
                            return Err("mismatched List element type");
                        }
                        Type::Bool
                    }
                    Op::ListJoin(x, sep) if ty(*sep)? == Type::Str => {
                        let (Type::List(i) | Type::Array(i, _)) = ty(*x)? else {
                            return Err("invalid List operand");
                        };
                        if layouts[i].fields[0].ty != Type::Str {
                            return Err("join requires List<str>");
                        }
                        Type::Str
                    }
                    Op::StrLen(x) | Op::StrByteLen(x) if ty(*x)? == Type::Str => Type::Int,
                    Op::StrContains(a, b) | Op::StrStartsWith(a, b) | Op::StrEndsWith(a, b)
                        if ty(*a)? == Type::Str && ty(*b)? == Type::Str =>
                    {
                        Type::Bool
                    }
                    Op::StrTrim(x)
                    | Op::StrTrimStart(x)
                    | Op::StrTrimEnd(x)
                    | Op::StrToUpper(x)
                    | Op::StrToLower(x)
                        if ty(*x)? == Type::Str =>
                    {
                        Type::Str
                    }
                    Op::StrRepeat(s, n) if ty(*s)? == Type::Str && ty(*n)? == Type::Int => {
                        Type::Str
                    }
                    Op::StrFind(s, needle) if ty(*s)? == Type::Str && ty(*needle)? == Type::Str => {
                        let Some(&Type::Option(i)) = self.locals.get(inst.dest) else {
                            return Err("invalid StrFind destination");
                        };
                        Type::Option(i)
                    }
                    Op::StrSubstring(s, a, b)
                        if ty(*s)? == Type::Str && ty(*a)? == Type::Int && ty(*b)? == Type::Int =>
                    {
                        Type::Str
                    }
                    Op::StrSplit(a, b) if ty(*a)? == Type::Str && ty(*b)? == Type::Str => {
                        let Some(&Type::List(i)) = self.locals.get(inst.dest) else {
                            return Err("invalid StrSplit destination");
                        };
                        if layouts[i].fields[0].ty != Type::Str {
                            return Err("invalid StrSplit destination");
                        }
                        Type::List(i)
                    }
                    Op::StrReplace(a, b, c)
                        if ty(*a)? == Type::Str && ty(*b)? == Type::Str && ty(*c)? == Type::Str =>
                    {
                        Type::Str
                    }
                    Op::StdCall(op, args) => {
                        for &a in args {
                            ty(a)?;
                        }
                        let Some(&dest_ty) = self.locals.get(inst.dest) else {
                            return Err("invalid StdCall destination");
                        };
                        match op {
                            StdFn::EnvArgs
                                if args.is_empty() && matches!(dest_ty, Type::List(_)) =>
                            {
                                dest_ty
                            }
                            StdFn::EnvHomeDir
                                if args.is_empty() && matches!(dest_ty, Type::Option(_)) =>
                            {
                                dest_ty
                            }
                            StdFn::EnvCurrentDir
                                if args.is_empty() && matches!(dest_ty, Type::Result(_)) =>
                            {
                                dest_ty
                            }
                            StdFn::EnvGet
                            | StdFn::PathFileName
                            | StdFn::PathParent
                            | StdFn::PathFileStem
                            | StdFn::PathExtension
                                if args.len() == 1
                                    && ty(args[0])? == Type::Str
                                    && matches!(dest_ty, Type::Option(_)) =>
                            {
                                dest_ty
                            }
                            StdFn::EnvExit | StdFn::TimeSleepMs | StdFn::RandSeed
                                if args.len() == 1 && ty(args[0])? == Type::Int =>
                            {
                                Type::Unit
                            }
                            StdFn::PathJoin
                                if args.len() == 2
                                    && ty(args[0])? == Type::Str
                                    && ty(args[1])? == Type::Str =>
                            {
                                Type::Str
                            }
                            StdFn::PathNormalize
                                if args.len() == 1 && ty(args[0])? == Type::Str =>
                            {
                                Type::Str
                            }
                            StdFn::PathIsAbsolute
                            | StdFn::FsExists
                            | StdFn::FsIsFile
                            | StdFn::FsIsDir
                                if args.len() == 1 && ty(args[0])? == Type::Str =>
                            {
                                Type::Bool
                            }
                            StdFn::Sha256 if args.len() == 1 && ty(args[0])? == Type::Bytes => {
                                Type::Bytes
                            }
                            StdFn::HmacSha256 | StdFn::SecureEq
                                if args.len() == 2
                                    && ty(args[0])? == Type::Bytes
                                    && ty(args[1])? == Type::Bytes =>
                            {
                                if *op == StdFn::SecureEq {
                                    Type::Bool
                                } else {
                                    Type::Bytes
                                }
                            }
                            StdFn::TimeFormat
                                if args.len() == 2
                                    && ty(args[0])? == Type::Int
                                    && ty(args[1])? == Type::Int
                                    && matches!(dest_ty, Type::Result(_)) =>
                            {
                                dest_ty
                            }
                            StdFn::FileSize
                            | StdFn::FileModified
                            | StdFn::FileSymlink
                            | StdFn::TempFile
                            | StdFn::TimeParse
                            | StdFn::EnvRemove
                            | StdFn::PathCanonicalize
                            | StdFn::FsReadText
                            | StdFn::FsListDir
                            | StdFn::FsCreateDirAll
                            | StdFn::FsRemoveDir
                            | StdFn::FsCreateDir
                            | StdFn::FsRemoveFile
                                if args.len() == 1
                                    && ty(args[0])? == Type::Str
                                    && matches!(dest_ty, Type::Result(_)) =>
                            {
                                dest_ty
                            }
                            StdFn::EnvSet
                            | StdFn::FsWriteText
                            | StdFn::FsAppendText
                            | StdFn::FsRename
                            | StdFn::FsCopy
                                if args.len() == 2
                                    && ty(args[0])? == Type::Str
                                    && ty(args[1])? == Type::Str
                                    && matches!(dest_ty, Type::Result(_)) =>
                            {
                                dest_ty
                            }
                            StdFn::TimeNowUnix
                            | StdFn::TimeNowMs
                            | StdFn::TimeMonotonicMs
                            | StdFn::TimeMonotonicNs
                            | StdFn::RandNextInt
                                if args.is_empty() =>
                            {
                                Type::Int
                            }
                            StdFn::TimeFormatUtc
                                if args.len() == 1 && ty(args[0])? == Type::Int =>
                            {
                                Type::Str
                            }
                            StdFn::RandIntRange | StdFn::RandSeededIntRange
                                if args.len() == 2
                                    && ty(args[0])? == Type::Int
                                    && ty(args[1])? == Type::Int =>
                            {
                                Type::Int
                            }
                            StdFn::RandFloat01 if args.is_empty() => Type::Float,
                            StdFn::ProcessOutputTimeout
                                if args.len() == 3
                                    && ty(args[0])? == Type::Str
                                    && matches!(ty(args[1])?, Type::List(_))
                                    && ty(args[2])? == Type::Int
                                    && matches!(dest_ty, Type::Result(_)) =>
                            {
                                dest_ty
                            }
                            StdFn::ProcessRun | StdFn::ProcessOutput | StdFn::ProcessOutputFull
                                if args.len() == 2
                                    && ty(args[0])? == Type::Str
                                    && matches!(ty(args[1])?, Type::List(_))
                                    && matches!(dest_ty, Type::Result(_)) =>
                            {
                                dest_ty
                            }
                            StdFn::CryptoBytesHex
                                if args.len() == 1
                                    && ty(args[0])? == Type::Int
                                    && matches!(dest_ty, Type::Result(_)) =>
                            {
                                dest_ty
                            }
                            StdFn::CryptoIntRange
                                if args.len() == 2
                                    && ty(args[0])? == Type::Int
                                    && ty(args[1])? == Type::Int
                                    && matches!(dest_ty, Type::Result(_)) =>
                            {
                                dest_ty
                            }
                            StdFn::BridgeOpen | StdFn::JsonMinify
                                if args.len() == 1
                                    && ty(args[0])? == Type::Str
                                    && matches!(dest_ty, Type::Result(_)) =>
                            {
                                dest_ty
                            }
                            StdFn::JsonIsValid
                                if args.len() == 1
                                    && ty(args[0])? == Type::Str
                                    && dest_ty == Type::Bool =>
                            {
                                Type::Bool
                            }
                            StdFn::JsonEscape
                                if args.len() == 1
                                    && ty(args[0])? == Type::Str
                                    && dest_ty == Type::Str =>
                            {
                                Type::Str
                            }
                            StdFn::RegexMatch
                            | StdFn::JsonGetStr
                            | StdFn::JsonGetInt
                            | StdFn::JsonGetBool
                                if args.len() == 2
                                    && ty(args[0])? == Type::Str
                                    && ty(args[1])? == Type::Str
                                    && matches!(dest_ty, Type::Result(_)) =>
                            {
                                dest_ty
                            }
                            StdFn::BridgeClose
                                if args.len() == 1
                                    && ty(args[0])? == Type::Int
                                    && matches!(dest_ty, Type::Result(_)) =>
                            {
                                dest_ty
                            }
                            StdFn::BridgeCallInt
                            | StdFn::BridgeCallBool
                            | StdFn::BridgeCallStr
                            | StdFn::BridgeCallBytesHex
                            | StdFn::BridgeCallBytes
                                if args.len() == 5
                                    && ty(args[0])? == Type::Int
                                    && ty(args[1])? == Type::Str
                                    && ty(args[2])? == Type::Int
                                    && ty(args[3])? == Type::Int
                                    && ty(args[4])? == Type::Str
                                    && matches!(dest_ty, Type::Result(_)) =>
                            {
                                dest_ty
                            }
                            StdFn::BytesEmpty if args.is_empty() && dest_ty == Type::Bytes => {
                                Type::Bytes
                            }
                            StdFn::AsyncSleep
                                if args.len() == 1
                                    && ty(args[0])? == Type::Int
                                    && matches!(dest_ty, Type::Task(_)) =>
                            {
                                dest_ty
                            }
                            StdFn::AsyncYield
                                if args.is_empty() && matches!(dest_ty, Type::Task(_)) =>
                            {
                                dest_ty
                            }
                            StdFn::BytesFromList
                                if args.len() == 1
                                    && matches!(ty(args[0])?, Type::List(_))
                                    && matches!(dest_ty, Type::Result(_)) =>
                            {
                                dest_ty
                            }
                            StdFn::BytesToList
                                if args.len() == 1
                                    && ty(args[0])? == Type::Bytes
                                    && matches!(dest_ty, Type::List(_)) =>
                            {
                                dest_ty
                            }
                            StdFn::BytesFromStr
                                if args.len() == 1
                                    && ty(args[0])? == Type::Str
                                    && dest_ty == Type::Bytes =>
                            {
                                Type::Bytes
                            }
                            StdFn::BytesToUtf8
                                if args.len() == 1
                                    && ty(args[0])? == Type::Bytes
                                    && matches!(dest_ty, Type::Result(_)) =>
                            {
                                dest_ty
                            }
                            StdFn::BytesLen
                                if args.len() == 1
                                    && ty(args[0])? == Type::Bytes
                                    && dest_ty == Type::Int =>
                            {
                                Type::Int
                            }
                            StdFn::BytesAt
                                if args.len() == 2
                                    && ty(args[0])? == Type::Bytes
                                    && ty(args[1])? == Type::Int
                                    && dest_ty == Type::Int =>
                            {
                                Type::Int
                            }
                            StdFn::BytesGetOpt
                                if args.len() == 2
                                    && ty(args[0])? == Type::Bytes
                                    && ty(args[1])? == Type::Int
                                    && matches!(dest_ty, Type::Option(_)) =>
                            {
                                dest_ty
                            }
                            StdFn::BytesSlice
                                if args.len() == 3
                                    && ty(args[0])? == Type::Bytes
                                    && ty(args[1])? == Type::Int
                                    && ty(args[2])? == Type::Int
                                    && dest_ty == Type::Bytes =>
                            {
                                Type::Bytes
                            }
                            StdFn::EncBase64Encode | StdFn::EncHexEncode
                                if args.len() == 1
                                    && ty(args[0])? == Type::Bytes
                                    && dest_ty == Type::Str =>
                            {
                                Type::Str
                            }
                            StdFn::EncUrlEncode
                                if args.len() == 1
                                    && ty(args[0])? == Type::Str
                                    && dest_ty == Type::Str =>
                            {
                                Type::Str
                            }
                            StdFn::EncBase64Decode
                            | StdFn::EncHexDecode
                            | StdFn::EncUrlDecode
                            | StdFn::FsReadBytes
                                if args.len() == 1
                                    && ty(args[0])? == Type::Str
                                    && matches!(dest_ty, Type::Result(_)) =>
                            {
                                dest_ty
                            }
                            StdFn::CryptoBytes
                                if args.len() == 1
                                    && ty(args[0])? == Type::Int
                                    && matches!(dest_ty, Type::Result(_)) =>
                            {
                                dest_ty
                            }
                            StdFn::FsWriteBytes
                                if args.len() == 2
                                    && ty(args[0])? == Type::Str
                                    && ty(args[1])? == Type::Bytes
                                    && matches!(dest_ty, Type::Result(_)) =>
                            {
                                dest_ty
                            }
                            StdFn::BridgeCallFloat
                                if args.len() == 5
                                    && ty(args[0])? == Type::Int
                                    && ty(args[1])? == Type::Str
                                    && ty(args[2])? == Type::Int
                                    && ty(args[3])? == Type::Float
                                    && ty(args[4])? == Type::Str
                                    && matches!(dest_ty, Type::Result(_)) =>
                            {
                                dest_ty
                            }
                            _ => return Err("invalid StdCall operands"),
                        }
                    }
                    Op::ParseInt(x) if ty(*x)? == Type::Str => {
                        let Some(&Type::Result(j)) = self.locals.get(inst.dest) else {
                            return Err("invalid ParseInt destination");
                        };
                        let fields = &layouts[j].fields;
                        if fields[0].ty != Type::Int
                            || !matches!(fields[1].ty, Type::Struct(e) if layouts[e].builtin_name == Some("ParseError"))
                        {
                            return Err("invalid ParseInt destination");
                        }
                        Type::Result(j)
                    }
                    Op::Unary(Kind::Minus, x) if matches!(ty(*x)?, Type::Int | Type::Float) => {
                        ty(*x)?
                    }
                    Op::Unary(Kind::Bang, x) if ty(*x)? == Type::Bool => Type::Bool,
                    Op::Binary(op, a, b) if ty(*a)? == ty(*b)? => match (op, ty(*a)?) {
                        (Kind::Plus, Type::Str) => Type::Str,
                        (Kind::Plus, Type::Bytes) => Type::Bytes,
                        (
                            Kind::Eq | Kind::Ne,
                            Type::Int | Type::Float | Type::Str | Type::Bytes | Type::Bool,
                        ) => Type::Bool,
                        (Kind::Lt | Kind::Le | Kind::Gt | Kind::Ge, Type::Int | Type::Float) => {
                            Type::Bool
                        }
                        (
                            Kind::Plus | Kind::Minus | Kind::Star | Kind::Slash | Kind::Percent,
                            Type::Int,
                        ) => Type::Int,
                        (Kind::Plus | Kind::Minus | Kind::Star | Kind::Slash, Type::Float) => {
                            Type::Float
                        }
                        _ => return Err("invalid binary operator"),
                    },
                    Op::TaskNew { poll_fn, args, .. } => {
                        let callee = functions.get(*poll_fn).ok_or("invalid task poll fn")?;
                        if !callee.is_async_poll {
                            return Err("task poll target must be async poll fn");
                        }
                        for &a in args {
                            let _ = ty(a)?;
                        }
                        let Some(&Type::Task(ti)) = self.locals.get(inst.dest) else {
                            return Err("invalid TaskNew destination");
                        };
                        Type::Task(ti)
                    }
                    Op::TaskState(t) | Op::TaskPollChild(t) if matches!(ty(*t)?, Type::Task(_)) => {
                        Type::Int
                    }
                    Op::TaskCancel(t) | Op::TaskIsDone(t) if matches!(ty(*t)?, Type::Task(_)) => {
                        Type::Bool
                    }
                    Op::TaskSave {
                        task,
                        child,
                        locals,
                        ..
                    } if matches!(ty(*task)?, Type::Task(_))
                        && matches!(ty(*child)?, Type::Task(_)) =>
                    {
                        for &(l, _, _) in locals {
                            if l >= self.locals.len() {
                                return Err("invalid TaskSave local");
                            }
                        }
                        Type::Unit
                    }
                    Op::TaskLoadLocal { task, .. } if matches!(ty(*task)?, Type::Task(_)) => *self
                        .locals
                        .get(inst.dest)
                        .ok_or("invalid TaskLoadLocal dest")?,
                    Op::TaskChild(task) if matches!(ty(*task)?, Type::Task(_)) => {
                        let Some(&Type::Task(ti)) = self.locals.get(inst.dest) else {
                            return Err("invalid TaskChild dest");
                        };
                        Type::Task(ti)
                    }
                    Op::TaskTakeResult(child) => {
                        let Type::Task(ti) = ty(*child)? else {
                            return Err("invalid TaskTakeResult source");
                        };
                        layouts[ti].fields[0].ty
                    }
                    Op::TaskComplete { task, value } if matches!(ty(*task)?, Type::Task(_)) => {
                        if let Some(v) = value {
                            let _ = ty(*v)?;
                        }
                        Type::Unit
                    }
                    Op::FnRef(target) => {
                        let callee = functions.get(*target).ok_or("invalid fn ref target")?;
                        let Some(&Type::Fn(sig_idx)) = self.locals.get(inst.dest) else {
                            return Err("invalid FnRef destination");
                        };
                        let layout = layouts.get(sig_idx).ok_or("invalid FnRef layout")?;
                        let env_offset = usize::from(callee.is_closure);
                        if layout.kind != LayoutKind::Fn
                            || layout.fields.len() != callee.arity - env_offset + 1
                            || layout.fields[0].ty != callee.result
                        {
                            return Err("mismatched FnRef signature");
                        }
                        for (field, &param_ty) in
                            layout.fields[1..].iter().zip(&callee.locals[env_offset..])
                        {
                            if field.ty != param_ty {
                                return Err("mismatched FnRef parameter type");
                            }
                        }
                        Type::Fn(sig_idx)
                    }
                    Op::Closure(target, captures) => {
                        let callee = functions.get(*target).ok_or("invalid closure target")?;
                        if !callee.is_closure {
                            return Err("closure target must be a closure function");
                        }
                        for &cap in captures {
                            let _ = ty(cap)?;
                        }
                        let Some(&Type::Fn(sig_idx)) = self.locals.get(inst.dest) else {
                            return Err("invalid Closure destination");
                        };
                        let layout = layouts.get(sig_idx).ok_or("invalid Closure layout")?;
                        if layout.kind != LayoutKind::Fn
                            || layout.fields.len() != callee.arity
                            || layout.fields[0].ty != callee.result
                        {
                            return Err("mismatched Closure signature");
                        }
                        for (field, &param_ty) in layout.fields[1..].iter().zip(&callee.locals[1..])
                        {
                            if field.ty != param_ty {
                                return Err("mismatched Closure parameter type");
                            }
                        }
                        Type::Fn(sig_idx)
                    }
                    Op::ClosureLoad { env, .. } => {
                        if ty(*env)? != Type::Str {
                            return Err("invalid ClosureLoad env");
                        }
                        *self
                            .locals
                            .get(inst.dest)
                            .ok_or("invalid ClosureLoad dest")?
                    }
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
                    Op::CallIndirect(callee, args) => {
                        let Type::Fn(sig_idx) = ty(*callee)? else {
                            return Err("invalid CallIndirect callee");
                        };
                        let layout = layouts.get(sig_idx).ok_or("invalid CallIndirect layout")?;
                        if layout.kind != LayoutKind::Fn || layout.fields.len() != args.len() + 1 {
                            return Err("invalid CallIndirect arity");
                        }
                        for (&arg, field) in args.iter().zip(&layout.fields[1..]) {
                            if ty(arg)? != field.ty {
                                return Err("invalid CallIndirect argument type");
                            }
                        }
                        layout.fields[0].ty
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
            match block.exit.ok_or("missing terminator")? {
                Exit::Return(value) => {
                    if scratch.is_some() && !staged {
                        return Err("unstaged Result return");
                    }
                    if value.map_or(Ok(Type::Unit), |v| read(v, &init))? != self.result {
                        return Err("invalid return type");
                    }
                }
                Exit::Fail(msg, _) => {
                    if read(msg, &init)? != Type::Str {
                        return Err("invalid fail message");
                    }
                }
                Exit::Jump(_) => {}
                Exit::Branch(test, _, _) => {
                    if read(test, &init)? != Type::Bool {
                        return Err("invalid branch condition");
                    }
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
            Op::Unit
            | Op::Int(_)
            | Op::Float(_)
            | Op::Bool(_)
            | Op::Str(_)
            | Op::FnRef(_)
            | Op::Flush
            | Op::ReadLine
            | Op::ListNew
            | Op::MapNew
            | Op::Enum { payload: None, .. } => {}
            Op::EndBorrow => visit(self.dest),
            Op::Result { payload: x, .. }
            | Op::ResultPayload { source: x, .. }
            | Op::EnumPayload { source: x, .. }
            | Op::Enum {
                payload: Some(x), ..
            }
            | Op::EnumTag(x)
            | Op::Propagate(x) => visit(*x),
            Op::Option(None) | Op::Input(None) => {}
            Op::Option(Some(x))
            | Op::Input(Some(x))
            | Op::Tag(x)
            | Op::Payload(x)
            | Op::Project(x, _) => visit(*x),
            Op::Replace(x) => {
                visit(*x);
                visit(self.dest);
            }
            Op::Construct(values) | Op::ArrayNew(values) => values.iter().copied().for_each(visit),
            Op::TaskNew { args, .. } => args.iter().copied().for_each(visit),
            Op::TaskState(x)
            | Op::TaskLoadLocal { task: x, .. }
            | Op::TaskChild(x)
            | Op::TaskPollChild(x)
            | Op::TaskTakeResult(x)
            | Op::TaskCancel(x)
            | Op::TaskIsDone(x) => visit(*x),
            Op::TaskSave {
                task,
                child,
                locals,
                ..
            } => {
                visit(*task);
                visit(*child);
                for &(l, _, _) in locals {
                    visit(l);
                }
            }
            Op::TaskComplete { task, value } => {
                visit(*task);
                if let Some(v) = value {
                    visit(*v);
                }
            }
            Op::Copy(x)
            | Op::Print(x)
            | Op::Write(x)
            | Op::ToStr(x)
            | Op::ParseInt(x)
            | Op::ToInt(x)
            | Op::IntToFloat(x)
            | Op::ParseFloat(x)
            | Op::ToFloat(x)
            | Op::FloatToInt(x)
            | Op::MathUnary(_, x)
            | Op::ListLen(x)
            | Op::ListPop(x)
            | Op::ListClear(x)
            | Op::MapLen(x)
            | Op::MapClear(x)
            | Op::MapKeys(x)
            | Op::StrLen(x)
            | Op::StrByteLen(x)
            | Op::StrTrim(x)
            | Op::StrTrimStart(x)
            | Op::StrTrimEnd(x)
            | Op::StrToUpper(x)
            | Op::StrToLower(x)
            | Op::Unary(_, x) => visit(*x),
            Op::Binary(_, x, y)
            | Op::MathBinary(_, x, y)
            | Op::ListGet(x, y)
            | Op::ListGetOpt(x, y)
            | Op::ListPush(x, y)
            | Op::ListRemove(x, y)
            | Op::ListContains(x, y)
            | Op::ListJoin(x, y)
            | Op::StrContains(x, y)
            | Op::StrStartsWith(x, y)
            | Op::StrEndsWith(x, y)
            | Op::StrSplit(x, y)
            | Op::StrRepeat(x, y)
            | Op::StrFind(x, y)
            | Op::MapContains(x, y)
            | Op::MapGet(x, y)
            | Op::MapRemove(x, y)
            | Op::MapInsert(x, y, None) => {
                visit(*x);
                visit(*y);
            }
            Op::ListSet(x, y, z)
            | Op::ListInsert(x, y, z)
            | Op::StrReplace(x, y, z)
            | Op::StrSubstring(x, y, z)
            | Op::MapInsert(x, y, Some(z)) => {
                visit(*x);
                visit(*y);
                visit(*z);
            }
            Op::Call(_, args) | Op::StdCall(_, args) | Op::Closure(_, args) => {
                args.iter().copied().for_each(visit)
            }
            Op::ClosureLoad { env, .. } => visit(*env),
            Op::CallIndirect(callee, args) => {
                visit(*callee);
                args.iter().copied().for_each(visit);
            }
        }
    }

    pub fn may_collect(&self, f: &Function) -> bool {
        match self.op {
            Op::Call(..)
            | Op::CallIndirect(..)
            | Op::Closure(..)
            | Op::Str(_)
            | Op::Write(_)
            | Op::Flush
            | Op::ReadLine
            | Op::Input(_)
            | Op::ToStr(_)
            | Op::ParseInt(_)
            | Op::ParseFloat(_)
            | Op::FloatToInt(_)
            | Op::ListNew
            | Op::ArrayNew(_)
            | Op::ListPush(_, _)
            | Op::ListInsert(_, _, _)
            | Op::ListJoin(_, _)
            | Op::MapNew
            | Op::MapInsert(_, _, _)
            | Op::MapKeys(_)
            | Op::StrTrim(_)
            | Op::StrTrimStart(_)
            | Op::StrTrimEnd(_)
            | Op::StrToUpper(_)
            | Op::StrToLower(_)
            | Op::StrSplit(_, _)
            | Op::StrReplace(_, _, _)
            | Op::StrRepeat(_, _)
            | Op::StrSubstring(_, _, _)
            | Op::StdCall(_, _)
            | Op::TaskNew { .. }
            | Op::TaskPollChild(_) => true,
            Op::Binary(Kind::Plus, ..) => f.locals[self.dest] == Type::Str,
            // Equality and print are synchronous leaves without heap access.
            Op::Unit
            | Op::EndBorrow
            | Op::Result { .. }
            | Op::ResultPayload { .. }
            | Op::Enum { .. }
            | Op::EnumTag(_)
            | Op::EnumPayload { .. }
            | Op::Propagate(_)
            | Op::Option(_)
            | Op::Tag(_)
            | Op::Payload(_)
            | Op::Construct(_)
            | Op::Replace(_)
            | Op::Project(..)
            | Op::Int(_)
            | Op::Float(_)
            | Op::Bool(_)
            | Op::Copy(_)
            | Op::Print(_)
            | Op::ToInt(_)
            | Op::IntToFloat(_)
            | Op::TaskState(_)
            | Op::TaskSave { .. }
            | Op::TaskLoadLocal { .. }
            | Op::TaskChild(_)
            | Op::TaskTakeResult(_)
            | Op::TaskComplete { .. }
            | Op::TaskCancel(_)
            | Op::TaskIsDone(_)
            | Op::ToFloat(_)
            | Op::MathUnary(..)
            | Op::MathBinary(..)
            | Op::ListLen(_)
            | Op::ListGet(_, _)
            | Op::ListGetOpt(_, _)
            | Op::ListSet(_, _, _)
            | Op::ListPop(_)
            | Op::ListRemove(_, _)
            | Op::ListClear(_)
            | Op::ListContains(_, _)
            | Op::MapLen(_)
            | Op::MapClear(_)
            | Op::MapContains(_, _)
            | Op::MapGet(_, _)
            | Op::MapRemove(_, _)
            | Op::StrLen(_)
            | Op::StrByteLen(_)
            | Op::StrContains(_, _)
            | Op::StrStartsWith(_, _)
            | Op::StrEndsWith(_, _)
            | Op::StrFind(_, _)
            | Op::Unary(..)
            | Op::FnRef(_)
            | Op::ClosureLoad { .. }
            | Op::Binary(..) => false,
        }
    }
}

impl Function {
    /// Requires validated MIR. Computes fixed-point backward root liveness and
    /// verifies every edge forward. Failure edges only pop the frame.
    pub fn root_plan(&self, layouts: &[Layout]) -> Result<Vec<RootPlan>, CompileError> {
        let managed = |x: Local| self.locals[x].width(layouts)[1] != 0;
        let n_blocks = self.blocks.len();
        let n_locals = self.locals.len();
        let mut live_in = vec![vec![false; n_locals]; n_blocks];
        let mut live_out = vec![vec![false; n_locals]; n_blocks];

        let mut changed = true;
        while changed {
            changed = false;
            for (i, block) in self.blocks.iter().enumerate().rev() {
                let mut out = vec![false; n_locals];
                match block.exit {
                    Some(Exit::Return(value)) => {
                        if let Some(x) = value {
                            out[x] = managed(x);
                        }
                    }
                    Some(Exit::Fail(msg, _)) => {
                        out[msg] = managed(msg);
                    }
                    Some(Exit::Jump(to)) => out.clone_from(&live_in[to]),
                    Some(Exit::Branch(_, yes, no)) => {
                        for (x, bit) in out.iter_mut().enumerate() {
                            *bit = live_in[yes][x] || live_in[no][x];
                        }
                    }
                    None => return Err(CompileError::Internal("missing MIR terminator".into())),
                }
                let mut cur = out.clone();
                for inst in block.instructions.iter().rev() {
                    if managed(inst.dest) {
                        cur[inst.dest] = false;
                    }
                    inst.inputs(|x| {
                        if managed(x) {
                            cur[x] = true;
                        }
                    });
                }
                if cur != live_in[i] {
                    live_in[i] = cur;
                    changed = true;
                }
                live_out[i] = out;
            }
        }

        let mut plans: Vec<_> = self.blocks.iter().map(|_| RootPlan::default()).collect();
        let mut clears = 0usize;
        let mut entry_seen = vec![vec![false; n_locals]; n_blocks];

        for (i, block) in self.blocks.iter().enumerate() {
            let mut live = live_out[i].clone();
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

            let targets: [Option<usize>; 2] = match block.exit {
                Some(Exit::Jump(to)) => [Some(to), None],
                Some(Exit::Branch(_, yes, no)) => [Some(yes), Some(no)],
                _ => [None, None],
            };
            for target in targets.into_iter().flatten() {
                for x in 0..n_locals {
                    if live_out[i][x] && !live_in[target][x] && !entry_seen[target][x] {
                        entry_seen[target][x] = true;
                        clears += self.locals[x].width(layouts)[1];
                        if clears > MAX_BRANCH_CLEARS {
                            return Err(CLEAR_LIMIT);
                        }
                        plans[target].entry.push(x);
                    }
                }
            }
        }
        for (x, &live) in live_in[0].iter().take(self.arity).enumerate() {
            if managed(x) && !live && !entry_seen[0][x] {
                entry_seen[0][x] = true;
                plans[0].entry.push(x);
            }
        }

        // Independently replay the stores forward. A slot read must have a
        // value on every edge. Dead values are cleared on entry to successors.
        for (i, block) in self.blocks.iter().enumerate() {
            let mut filled = live_in[i].clone();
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
                sent == live_in[to]
            };
            let valid = match block.exit {
                Some(Exit::Branch(_, a, b)) => edge(a) && edge(b),
                Some(Exit::Jump(to)) => edge(to),
                Some(Exit::Return(value)) => filled
                    .iter()
                    .enumerate()
                    .all(|(x, &rooted)| rooted == (value == Some(x) && managed(x))),
                Some(Exit::Fail(msg, _)) => filled
                    .iter()
                    .enumerate()
                    .all(|(x, &rooted)| rooted == (x == msg && managed(x))),
                None => false,
            };
            if !valid {
                return Err(CompileError::Internal("invalid MIR root transition".into()));
            }
        }
        Ok(plans)
    }
}
