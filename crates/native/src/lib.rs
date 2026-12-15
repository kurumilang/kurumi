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
}

pub fn object(program: &Program, release: bool) -> std::result::Result<Vec<u8>, CompileError> {
    program.validate()?;
    emit(program, release).map_err(classify)
}

fn classify(error: Box<dyn std::error::Error>) -> CompileError {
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
        // MIR bounds keep all offsets below 256 KiB. A single frame gives each
        // local room for a pointer/length pair and keeps call outputs disjoint.
        let frame = b.create_sized_stack_slot(StackSlotData::new(
            StackSlotKind::ExplicitSlot,
            (f.locals.len().max(1) * 16) as u32,
            3,
        ));
        let mut arg = 1;
        for (local, &ty) in f.locals[..f.arity].iter().enumerate() {
            for i in 0..parts(ty).len() {
                b.ins()
                    .stack_store(I64, params[arg], frame, offset(local, i));
                arg += 1;
            }
        }
        let mut emitter = Emitter {
            b,
            module: &mut module,
            ids: &ids,
            frame,
            context,
            f,
        };
        for (i, block) in f.blocks.iter().enumerate() {
            if i != 0 {
                emitter.b.switch_to_block(blocks[i]);
            }
            for inst in &block.instructions {
                emitter.instruction(inst)?;
            }
            match block.exit.ok_or("missing terminator")? {
                Exit::Jump(to) => {
                    emitter.b.ins().jump(blocks[to], &[]);
                }
                Exit::Branch(test, yes, no) => {
                    let v = emitter.load(test, 0);
                    emitter.b.ins().brif(v, blocks[yes], &[], blocks[no], &[]);
                }
                Exit::Return(result) => {
                    if let Some(local) = result {
                        for j in 0..parts(f.result).len() {
                            let v = emitter.load(local, j);
                            emitter
                                .b
                                .ins()
                                .store(MemFlagsData::new(), v, output, (j * 8) as i32);
                        }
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
        Type::Int => &[I64],
        Type::Bool => &[I8],
        Type::Str => &[I64, I64],
    }
}

fn offset(local: Local, part: usize) -> i32 {
    (local * 16 + part * 8) as i32
}

enum Failure {
    Overflow(usize),
    ZeroDivisor(usize),
    Propagate(Value),
}

struct Emitter<'a, 'b> {
    b: FunctionBuilder<'a>,
    module: &'b mut ObjectModule,
    ids: &'b Symbols,
    frame: StackSlot,
    context: Value,
    f: &'b Function,
}

impl Emitter<'_, '_> {
    fn load(&mut self, local: Local, part: usize) -> Value {
        let ty = parts(self.f.locals[local])[part];
        self.b
            .ins()
            .stack_load(I64, ty, self.frame, offset(local, part))
    }
    fn store(&mut self, local: Local, part: usize, value: Value) {
        self.b
            .ins()
            .stack_store(I64, value, self.frame, offset(local, part));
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
            Failure::Propagate(status) => status,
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
        self.b.ins().return_(&[code]);
        self.b.switch_to_block(ok);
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
                self.store(dest, 1, len);
                self.b.ins().symbol_value(I64, global)
            }
            Op::Copy(src) => {
                for i in 0..parts(self.f.locals[*src]).len() {
                    let v = self.load(*src, i);
                    self.store(dest, i, v);
                }
                return Ok(());
            }
            Op::Call(target, args) => {
                let mut values = vec![self.context];
                for &arg in args {
                    for i in 0..parts(self.f.locals[arg]).len() {
                        values.push(self.load(arg, i));
                    }
                }
                let zero = self.b.ins().iconst(I64, 0);
                self.store(dest, 0, zero);
                self.store(dest, 1, zero);
                values.push(self.b.ins().stack_addr(I64, self.frame, offset(dest, 0)));
                let status = self.call(self.ids.functions[*target], &values);
                self.propagate(status);
                return Ok(());
            }
            Op::Print(arg) => {
                let ptr = self.load(*arg, 0);
                let len = self.load(*arg, 1);
                let pos = self.b.ins().iconst(I64, at as i64);
                let status = self.call(self.ids.print, &[self.context, ptr, len, pos]);
                self.propagate(status);
                return Ok(());
            }
            Op::Unary(op, x) => {
                let a = self.load(*x, 0);
                if *op == Kind::Bang {
                    self.b.ins().bxor_imm_u(a, 1)
                } else {
                    let min = self.b.ins().icmp_imm_s(IntCC::Equal, a, i64::MIN);
                    self.guard(min, Failure::Overflow(at));
                    self.b.ins().ineg(a)
                }
            }
            Op::Binary(op, x, y) => {
                let a = self.load(*x, 0);
                let b = self.load(*y, 0);
                if self.f.locals[*x] == Type::Str {
                    let n = self.load(*x, 1);
                    let m = self.load(*y, 1);
                    let eq = self.call(self.ids.equal, &[a, n, b, m]);
                    let cc = if *op == Kind::Eq {
                        IntCC::NotEqual
                    } else {
                        IntCC::Equal
                    };
                    self.b.ins().icmp_imm_s(cc, eq, 0)
                } else {
                    self.binary(*op, a, b, at)
                }
            }
        };
        self.store(dest, 0, value);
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
