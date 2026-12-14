#![forbid(unsafe_code)]

use cranelift_codegen::{
    ir::{
        AbiParam, InstBuilder, MemFlagsData, StackSlotData, StackSlotKind, Value,
        types::{I32, I64},
    },
    isa,
    settings::{self, Configurable},
};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_module::{Linkage, Module, default_libcall_names};
use cranelift_object::{ObjectBuilder, ObjectModule};

const ARG0: i32 = 16;
const ARG1: i32 = 24;
const KEEP: i32 = 32;
const TEMP: i32 = 40;
const SECOND: i32 = 48;
const RESULT: i32 = 56;

fn store(b: &mut FunctionBuilder, base: Value, offset: i32, value: Value) {
    b.ins().store(MemFlagsData::new(), value, base, offset);
}

fn load(b: &mut FunctionBuilder, base: Value, offset: i32) -> Value {
    b.ins().load(I64, MemFlagsData::new(), base, offset)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let profile = args.next().ok_or("missing optimization level")?;
    let variant = args.next().ok_or("missing variant")?;
    if !matches!(
        variant.as_str(),
        "valid" | "temporary" | "ancestor" | "result" | "stale" | "premature"
    ) {
        return Err("unknown variant".into());
    }
    let mut flags = settings::builder();
    flags.set("is_pic", "true")?;
    flags.set("enable_verifier", "true")?;
    flags.set("opt_level", &profile)?;
    let target = "x86_64-unknown-linux-gnu"
        .parse()
        .map_err(|_| "invalid target")?;
    let isa = isa::lookup(target)?.finish(settings::Flags::new(flags))?;
    let mut m = ObjectModule::new(ObjectBuilder::new(isa, "e02", default_libcall_names())?);
    let mut sig = m.make_signature();
    sig.params.push(AbiParam::new(I64));
    let poll = m.declare_function("poll_roots", Linkage::Import, &sig)?;
    sig.returns.push(AbiParam::new(I64));
    let alloc = m.declare_function("allocate", Linkage::Import, &sig)?;
    let mut ctx = m.make_context();
    ctx.func.signature.params.resize(7, AbiParam::new(I64));
    ctx.func.signature.returns.push(AbiParam::new(I32));
    let walk = m.declare_function("walk", Linkage::Export, &ctx.func.signature)?;
    let recurse = m.declare_func_in_func(walk, &mut ctx.func);
    let poll = m.declare_func_in_func(poll, &mut ctx.func);
    let alloc = m.declare_func_in_func(alloc, &mut ctx.func);
    let mut frontend = FunctionBuilderContext::new();
    let mut b = FunctionBuilder::new(&mut ctx.func, &mut frontend);
    let [
        entry,
        nested,
        returned,
        leaf,
        select,
        left,
        right,
        partial,
        success,
        fail,
        cleanup,
    ] = std::array::from_fn(|_| b.create_block());
    b.append_block_params_for_function_params(entry);
    b.append_block_param(select, I64);
    b.append_block_param(select, I64);
    b.append_block_param(partial, I64);
    b.append_block_param(cleanup, I32);
    b.switch_to_block(entry);
    let &[context, depth, choose_right, abort, x, y, out] = b.block_params(entry) else {
        return Err("unexpected signature".into());
    };
    let slot = b.create_sized_stack_slot(StackSlotData::new(StackSlotKind::ExplicitSlot, 72, 3));
    let frame = b.ins().stack_addr(I64, slot, 0);
    let previous = load(&mut b, context, 0);
    let null = b.ins().iconst(I64, 0);
    let count = b.ins().iconst(I64, 7);
    store(&mut b, frame, 0, previous);
    store(&mut b, frame, 8, count);
    store(&mut b, frame, ARG0, x);
    store(&mut b, frame, ARG1, y);
    for offset in [KEEP, TEMP, SECOND, RESULT, RESULT + 8] {
        store(&mut b, frame, offset, null);
    }
    store(&mut b, context, 0, frame);

    // Each allocation scans the chain before issuing a fresh object.
    for offset in [KEEP, TEMP, SECOND] {
        let call = b.ins().call(alloc, &[context]);
        let value = b.inst_results(call)[0];
        if !(offset == TEMP && variant == "temporary") {
            store(&mut b, frame, offset, value);
        }
    }
    b.ins().call(poll, &[context]);
    b.ins().brif(depth, nested, &[], leaf, &[]);

    b.switch_to_block(nested);
    let next = b.ins().iadd_imm_s(depth, -1);
    let first = load(&mut b, frame, TEMP);
    let second = load(&mut b, frame, SECOND);
    let result = b.ins().stack_addr(I64, slot, RESULT);
    if variant == "ancestor" {
        store(&mut b, frame, KEEP, null);
    }
    let call = b.ins().call(
        recurse,
        &[context, next, choose_right, abort, first, second, result],
    );
    let status = b.inst_results(call)[0];
    // Observe both result fields before any successful read, including on failure.
    b.ins().call(poll, &[context]);
    b.ins().brif(status, fail, &[], returned, &[]);

    for (block, offset) in [(returned, RESULT), (leaf, TEMP)] {
        b.switch_to_block(block);
        let a = load(&mut b, frame, offset);
        let c = load(&mut b, frame, offset + 8);
        b.ins().jump(select, &[a.into(), c.into()]);
    }
    b.switch_to_block(select);
    let a = b.block_params(select)[0];
    let c = b.block_params(select)[1];
    b.ins().brif(choose_right, right, &[], left, &[]);
    b.switch_to_block(left);
    b.ins().jump(partial, &[a.into()]);
    b.switch_to_block(right);
    b.ins().jump(partial, &[c.into()]);

    // Build the pair privately. The caller's two slots stay null until success.
    b.switch_to_block(partial);
    let selected = b.block_params(partial)[0];
    store(&mut b, frame, TEMP, selected);
    if variant == "premature" {
        store(&mut b, out, 0, selected);
    }
    if variant != "stale" {
        store(&mut b, frame, SECOND, null);
    }
    for offset in [RESULT, RESULT + 8] {
        store(&mut b, frame, offset, null);
    }
    b.ins().call(poll, &[context]);
    b.ins().brif(abort, fail, &[], success, &[]);

    b.switch_to_block(success);
    let first = load(&mut b, frame, TEMP);
    let keep = load(&mut b, frame, KEEP);
    if variant != "result" {
        store(&mut b, out, 0, first);
    }
    store(&mut b, out, 8, keep);
    let ok = b.ins().iconst(I32, 0);
    b.ins().jump(cleanup, &[ok.into()]);

    b.switch_to_block(fail);
    let failed = b.ins().iconst(I32, 70);
    b.ins().jump(cleanup, &[failed.into()]);
    b.switch_to_block(cleanup);
    let status = b.block_params(cleanup)[0];
    let parent = load(&mut b, frame, 0);
    store(&mut b, context, 0, parent);
    b.ins().return_(&[status]);
    b.seal_all_blocks();
    b.finalize(m.target_config());
    m.define_function(walk, &mut ctx)?;
    std::fs::write(format!("{profile}-{variant}.o"), m.finish().emit()?)?;
    Ok(())
}
