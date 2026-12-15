#![forbid(unsafe_code)]

use cranelift_codegen::{
    CodegenError,
    ir::{
        AbiParam, InstBuilder, MemFlagsData, StackSlot, StackSlotData, StackSlotKind, Value,
        condcodes::IntCC,
        types::{I8, I32, I64},
    },
    isa,
    settings::{self, Configurable},
};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_module::{
    DataDescription, FuncId, Linkage, Module, ModuleError, default_libcall_names,
};
use cranelift_object::{ObjectBuilder, ObjectModule};
use kurumi_compiler::{
    CompileError, Kind, Type,
    mir::{Exit, Function, Instruction, Local, Op, Program},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub const SUPPORT: &[u8] = include_bytes!("support.c");
pub const RUNTIME: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/libkurumi.a"));

struct Symbols {
    functions: Vec<FuncId>,
    print: FuncId,
    fail: FuncId,
    equal: FuncId,
    enter: FuncId,
    leave: FuncId,
    alloc: FuncId,
    copy: FuncId,
}

pub fn object(program: &Program, release: bool) -> std::result::Result<Vec<u8>, CompileError> {
    program.validate()?;
    emit(program, release).map_err(classify)
}

fn classify(error: Box<dyn std::error::Error>) -> CompileError {
    let error = match error.downcast::<CompileError>() {
        Ok(error) => return *error,
        Err(error) => error,
    };
    match error.downcast_ref::<ModuleError>() {
        Some(ModuleError::Compilation(
            CodegenError::ImplLimitExceeded | CodegenError::CodeTooLarge,
        )) => CompileError::Limit("function exceeds Cranelift implementation limits"),
        _ => CompileError::Internal(format!("native code generation failed: {error}")),
    }
}

fn emit(program: &Program, release: bool) -> Result<Vec<u8>> {
    let mut flags = settings::builder();
    flags.set("opt_level", if release { "speed" } else { "none" })?;
    flags.set("is_pic", "true")?;
    flags.set("enable_verifier", "true")?;
    flags.set("enable_probestack", "true")?;
    flags.set("probestack_strategy", "inline")?;
    flags.set("probestack_size_log2", "12")?;
    let target = "x86_64-unknown-linux-gnu"
        .parse()
        .map_err(|_| "invalid Linux target")?;
    let isa = isa::lookup(target)?.finish(settings::Flags::new(flags))?;
    let mut module = ObjectModule::new(ObjectBuilder::new(isa, "kurumi", default_libcall_names())?);
    let mut import = |name: &str, count: usize| -> Result<FuncId> {
        let mut sig = module.make_signature();
        sig.params.resize(count, AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I32));
        Ok(module.declare_function(name, Linkage::Import, &sig)?)
    };
    let mut ids = Symbols {
        print: import("kr_print_v1", 4)?,
        fail: import("kr_fail_v1", 3)?,
        equal: import("kr_equal_v1", 4)?,
        enter: import("kr_enter_v1", 3)?,
        leave: import("kr_leave_v1", 2)?,
        alloc: import("kr_alloc_v1", 5)?,
        copy: import("kr_copy_v1", 5)?,
        functions: Vec::new(),
    };
    for (i, f) in program.functions.iter().enumerate() {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64)); // context
        for &ty in &f.locals[..f.arity] {
            for &part in parts(ty) {
                sig.params.push(AbiParam::new(part));
            }
        }
        sig.params.push(AbiParam::new(I64)); // result address
        sig.returns.push(AbiParam::new(I32));
        let id = if i == program.entry {
            module.declare_function("kr_main_v1", Linkage::Export, &sig)?
        } else {
            module.declare_function(&format!("kr_fn_{i}"), Linkage::Local, &sig)?
        };
        ids.functions.push(id);
    }

    let mut ctx = module.make_context();
    let mut builders = FunctionBuilderContext::new();
    for (f, &id) in program.functions.iter().zip(&ids.functions) {
        ctx.func.signature = module
            .declarations()
            .get_function_decl(id)
            .signature
            .clone();
        let mut b = FunctionBuilder::new(&mut ctx.func, &mut builders);
        let blocks: Vec<_> = f.blocks.iter().map(|_| b.create_block()).collect();
        b.append_block_params_for_function_params(blocks[0]);
        b.switch_to_block(blocks[0]);
        let params = b.block_params(blocks[0]).to_vec();
        let context = params[0];
        let output = params[params.len() - 1];
        let plans = f.root_plan()?;
        // Registered words are contiguous. Scalar locals never appear in the
        // traced prefix. The MIR limit bounds the whole frame to 128 KiB + 16.
        let count = f.locals.iter().filter(|&&t| t == Type::Str).count();
        let mut root = 0;
        let mut scalar = count;
        let offsets = f
            .locals
            .iter()
            .map(|ty| {
                let next = if *ty == Type::Str {
                    &mut root
                } else {
                    &mut scalar
                };
                let offset = 16 + *next * 8;
                *next += 1;
                offset as i32
            })
            .collect();
        let frame = b.create_sized_stack_slot(StackSlotData::new(
            StackSlotKind::ExplicitSlot,
            (16 + f.locals.len() * 8) as u32,
            3,
        ));
        let base = b.ins().stack_addr(I64, frame, 0);
        let mut emitter = Emitter {
            b,
            module: &mut module,
            ids: &ids,
            frame,
            context,
            f,
            offsets,
            base,
            has_roots: count != 0,
        };
        if count != 0 {
            let n = emitter.b.ins().iconst(I64, count as i64);
            let status = emitter.call(ids.enter, &[context, base, n]);
            emitter.frame_status(status);
        }
        let mut arg = 1;
        for (local, &ty) in f.locals[..f.arity].iter().enumerate() {
            if ty != Type::Unit {
                emitter.store(local, params[arg]);
                arg += 1;
            }
        }
        for (i, block) in f.blocks.iter().enumerate() {
            if i != 0 {
                emitter.b.switch_to_block(blocks[i]);
            }
            emitter.clear(&plans[i].entry);
            for (inst, dead) in block.instructions.iter().zip(&plans[i].after) {
                emitter.instruction(inst)?;
                emitter.clear(dead);
            }
            match block.exit.ok_or("missing terminator")? {
                Exit::Jump(to) => {
                    emitter.b.ins().jump(blocks[to], &[]);
                }
                Exit::Branch(test, yes, no) => {
                    let v = emitter.load(test);
                    emitter.b.ins().brif(v, blocks[yes], &[], blocks[no], &[]);
                }
                Exit::Return(result) => {
                    let value = result
                        .filter(|_| f.result != Type::Unit)
                        .map(|local| emitter.load(local));
                    // Leave cannot collect. Publish only after successful cleanup.
                    if emitter.has_roots {
                        let status = emitter.call(ids.leave, &[context, base]);
                        emitter.frame_status(status);
                    }
                    if let Some(v) = value {
                        emitter.b.ins().store(MemFlagsData::new(), v, output, 0);
                    }
                    let ok = emitter.b.ins().iconst(I32, 0);
                    emitter.b.ins().return_(&[ok]);
                }
            }
        }
        emitter.b.seal_all_blocks();
        emitter.b.finalize(emitter.module.target_config());
        module.define_function(id, &mut ctx)?;
        module.clear_context(&mut ctx);
    }
    Ok(module.finish().emit()?)
}

fn parts(ty: Type) -> &'static [cranelift_codegen::ir::Type] {
    match ty {
        Type::Unit => &[],
        Type::Int | Type::Str => &[I64],
        Type::Bool => &[I8],
    }
}

enum Failure {
    Allocation(Value, usize),
    Overflow(usize),
    ZeroDivisor(usize),
    Propagate(Value),
    Frame(Value),
}

struct Emitter<'a, 'b> {
    b: FunctionBuilder<'a>,
    module: &'b mut ObjectModule,
    ids: &'b Symbols,
    frame: StackSlot,
    offsets: Vec<i32>,
    base: Value,
    has_roots: bool,
    context: Value,
    f: &'b Function,
}

impl Emitter<'_, '_> {
    fn load(&mut self, local: Local) -> Value {
        let ty = parts(self.f.locals[local])[0];
        self.b
            .ins()
            .stack_load(I64, ty, self.frame, self.offsets[local])
    }
    fn store(&mut self, local: Local, value: Value) {
        self.b
            .ins()
            .stack_store(I64, value, self.frame, self.offsets[local]);
    }
    fn clear(&mut self, dead: &[Local]) {
        for &x in dead {
            let zero = self.b.ins().iconst(I64, 0);
            self.store(x, zero);
        }
    }
    fn string(&mut self, local: Local) -> (Value, Value) {
        let header = self.load(local);
        let len = self.b.ins().load(I64, MemFlagsData::new(), header, 8);
        (self.b.ins().iadd_imm_s(header, 16), len)
    }
    fn allocate(&mut self, dest: Local, len: Value, at: usize) -> Value {
        self.clear(&[dest]);
        let index = self
            .b
            .ins()
            .iconst(I64, i64::from((self.offsets[dest] - 16) / 8));
        let align = self.b.ins().iconst(I64, 1);
        let status = self.call(
            self.ids.alloc,
            &[self.context, self.base, index, len, align],
        );
        let failed = self.b.ins().icmp_imm_s(IntCC::NotEqual, status, 0);
        self.guard(failed, Failure::Allocation(status, at));
        let header = self.load(dest);
        self.b.ins().iadd_imm_s(header, 16)
    }
    fn call(&mut self, id: FuncId, args: &[Value]) -> Value {
        let r = self.module.declare_func_in_func(id, self.b.func);
        let call = self.b.ins().call(r, args);
        self.b.inst_results(call)[0]
    }
    fn guard(&mut self, failed: Value, failure: Failure) {
        let fail = self.b.create_block();
        let ok = self.b.create_block();
        self.b.ins().brif(failed, fail, &[], ok, &[]);
        self.b.switch_to_block(fail);
        let code = match failure {
            Failure::Propagate(status) | Failure::Frame(status) => status,
            Failure::Allocation(status, at) => {
                let exhausted = self.b.ins().icmp_imm_s(IntCC::Equal, status, 70);
                let oom = self.b.ins().iconst(I64, 4);
                let invalid = self.b.ins().iconst(I64, 5);
                let kind = self.b.ins().select(exhausted, oom, invalid);
                let pos = self.b.ins().iconst(I64, at as i64);
                self.call(self.ids.fail, &[self.context, kind, pos]);
                status
            }
            Failure::Overflow(at) | Failure::ZeroDivisor(at) => {
                let reason = if matches!(failure, Failure::Overflow(_)) {
                    1
                } else {
                    2
                };
                let kind = self.b.ins().iconst(I64, reason);
                let pos = self.b.ins().iconst(I64, at as i64);
                self.call(self.ids.fail, &[self.context, kind, pos])
            }
        };
        if self.has_roots && !matches!(failure, Failure::Frame(_)) {
            let cleanup = self.call(self.ids.leave, &[self.context, self.base]);
            let failed = self.b.ins().icmp_imm_s(IntCC::NotEqual, cleanup, 0);
            let result = self.b.ins().select(failed, cleanup, code);
            self.b.ins().return_(&[result]);
        } else {
            self.b.ins().return_(&[code]);
        }
        self.b.switch_to_block(ok);
    }
    // Neither failed entry nor failed removal permits another pop.
    fn frame_status(&mut self, status: Value) {
        let failed = self.b.ins().icmp_imm_s(IntCC::NotEqual, status, 0);
        self.guard(failed, Failure::Frame(status));
    }
    fn propagate(&mut self, status: Value) {
        let failed = self.b.ins().icmp_imm_s(IntCC::NotEqual, status, 0);
        self.guard(failed, Failure::Propagate(status));
    }
    fn instruction(&mut self, inst: &Instruction) -> Result<()> {
        let dest = inst.dest;
        let at = inst.span.start;
        let value = match &inst.op {
            Op::Int(n) => self.b.ins().iconst(I64, *n),
            Op::Bool(v) => self.b.ins().iconst(I8, i64::from(*v)),
            Op::Str(text) => {
                let mut data = DataDescription::new();
                // Keep even an empty slice backed by an addressable object.
                data.define(if text.is_empty() {
                    Box::new([0])
                } else {
                    text.as_bytes().into()
                });
                let id = self.module.declare_anonymous_data(false, false)?;
                self.module.define_data(id, &data)?;
                let global = self.module.declare_data_in_func(id, self.b.func);
                let len = self.b.ins().iconst(I64, text.len() as i64);
                let out = self.allocate(dest, len, at);
                let src = self.b.ins().symbol_value(I64, global);
                let zero = self.b.ins().iconst(I64, 0);
                self.call(self.ids.copy, &[out, src, len, src, zero]);
                return Ok(());
            }
            Op::Copy(src) => {
                if self.f.locals[*src] == Type::Unit {
                    return Ok(());
                }
                self.load(*src)
            }
            Op::Call(target, args) => {
                let mut values = vec![self.context];
                for &arg in args {
                    if self.f.locals[arg] != Type::Unit {
                        values.push(self.load(arg));
                    }
                }
                self.clear(&[dest]);
                values.push(self.b.ins().stack_addr(I64, self.frame, self.offsets[dest]));
                let status = self.call(self.ids.functions[*target], &values);
                self.propagate(status);
                return Ok(());
            }
            Op::Print(arg) => {
                let (ptr, len) = self.string(*arg);
                let pos = self.b.ins().iconst(I64, at as i64);
                let status = self.call(self.ids.print, &[self.context, ptr, len, pos]);
                self.propagate(status);
                return Ok(());
            }
            Op::Unary(op, x) => {
                let a = self.load(*x);
                if *op == Kind::Bang {
                    self.b.ins().bxor_imm_u(a, 1)
                } else {
                    let min = self.b.ins().icmp_imm_s(IntCC::Equal, a, i64::MIN);
                    self.guard(min, Failure::Overflow(at));
                    self.b.ins().ineg(a)
                }
            }
            Op::Binary(op, x, y) => {
                if self.f.locals[*x] == Type::Str {
                    if *op == Kind::Plus {
                        let (_, n) = self.string(*x);
                        let (_, m) = self.string(*y);
                        let (len, overflow) = self.b.ins().uadd_overflow(n, m);
                        let exhausted = self.b.ins().iconst(I32, 70);
                        self.guard(overflow, Failure::Allocation(exhausted, at));
                        let out = self.allocate(dest, len, at);
                        let (a, n) = self.string(*x);
                        let (b, m) = self.string(*y);
                        self.call(self.ids.copy, &[out, a, n, b, m]);
                        return Ok(());
                    }
                    let (a, n) = self.string(*x);
                    let (b, m) = self.string(*y);
                    let eq = self.call(self.ids.equal, &[a, n, b, m]);
                    let cc = if *op == Kind::Eq {
                        IntCC::NotEqual
                    } else {
                        IntCC::Equal
                    };
                    self.b.ins().icmp_imm_s(cc, eq, 0)
                } else {
                    let a = self.load(*x);
                    let b = self.load(*y);
                    self.binary(*op, a, b, at)
                }
            }
        };
        self.store(dest, value);
        Ok(())
    }
    fn binary(&mut self, op: Kind, a: Value, b: Value, at: usize) -> Value {
        use Kind::*;
        let (value, overflow) = match op {
            Plus => self.b.ins().sadd_overflow(a, b),
            Minus => self.b.ins().ssub_overflow(a, b),
            Star => self.b.ins().smul_overflow(a, b),
            Slash | Percent => {
                let zero = self.b.ins().icmp_imm_s(IntCC::Equal, b, 0);
                self.guard(zero, Failure::ZeroDivisor(at));
                let min = self.b.ins().icmp_imm_s(IntCC::Equal, a, i64::MIN);
                let neg = self.b.ins().icmp_imm_s(IntCC::Equal, b, -1);
                let overflow = self.b.ins().band(min, neg);
                self.guard(overflow, Failure::Overflow(at));
                return if op == Slash {
                    self.b.ins().sdiv(a, b)
                } else {
                    self.b.ins().srem(a, b)
                };
            }
            _ => {
                let cc = match op {
                    Eq => IntCC::Equal,
                    Ne => IntCC::NotEqual,
                    Lt => IntCC::SignedLessThan,
                    Le => IntCC::SignedLessThanOrEqual,
                    Gt => IntCC::SignedGreaterThan,
                    Ge => IntCC::SignedGreaterThanOrEqual,
                    _ => unreachable!("validated operator"),
                };
                return self.b.ins().icmp(cc, a, b);
            }
        };
        self.guard(overflow, Failure::Overflow(at));
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cranelift_limits_and_verifier_failures_are_distinct() {
        for error in [CodegenError::ImplLimitExceeded, CodegenError::CodeTooLarge] {
            assert!(matches!(
                classify(Box::new(ModuleError::Compilation(error))),
                CompileError::Limit(_)
            ));
        }
        let verifier = CodegenError::Verifier(Default::default());
        assert!(matches!(
            classify(Box::new(ModuleError::Compilation(verifier))),
            CompileError::Internal(_)
        ));
    }
}
