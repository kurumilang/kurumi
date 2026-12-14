#![forbid(unsafe_code)]
use cranelift_codegen::{
    ir::{
        AbiParam, InstBuilder,
        types::{I32, I64},
    },
    isa,
    settings::{self, Configurable},
};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_module::{Linkage, Module, default_libcall_names};
use cranelift_object::{ObjectBuilder, ObjectModule};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut flags = settings::builder();
    flags.set("is_pic", "true")?;
    let target = "x86_64-unknown-linux-gnu"
        .parse()
        .map_err(|_| "invalid target")?;
    let isa = isa::lookup(target)?.finish(settings::Flags::new(flags))?;
    let mut m = ObjectModule::new(ObjectBuilder::new(isa, "e01", default_libcall_names())?);
    let mut report_sig = m.make_signature();
    report_sig.params.push(AbiParam::new(I64));
    report_sig.returns.push(AbiParam::new(I32));
    let report = m.declare_function("e01_report", Linkage::Import, &report_sig)?;

    let mut ctx = m.make_context();
    let mut builder = FunctionBuilderContext::new();
    ctx.func.signature.params.push(AbiParam::new(I64));
    ctx.func.signature.returns.push(AbiParam::new(I64));
    let calc = m.declare_function("e01_calc", Linkage::Local, &ctx.func.signature)?;
    {
        let mut b = FunctionBuilder::new(&mut ctx.func, &mut builder);
        let entry = b.create_block();
        b.append_block_params_for_function_params(entry);
        b.switch_to_block(entry);
        let x = b.block_params(entry)[0];
        let y = b.ins().imul_imm_s(x, 7);
        b.ins().return_(&[y]);
        b.seal_all_blocks();
        b.finalize(m.target_config());
    }
    println!("{}", ctx.func.display());
    m.define_function(calc, &mut ctx)?;
    m.clear_context(&mut ctx);
    ctx.func.signature.returns.push(AbiParam::new(I32));
    let main = m.declare_function("main", Linkage::Export, &ctx.func.signature)?;
    {
        let f = m.declare_func_in_func(calc, &mut ctx.func);
        let r = m.declare_func_in_func(report, &mut ctx.func);
        let mut b = FunctionBuilder::new(&mut ctx.func, &mut builder);
        let entry = b.create_block();
        b.switch_to_block(entry);
        let six = b.ins().iconst(I64, 6);
        let product = b.ins().call(f, &[six]);
        let value = b.inst_results(product)[0];
        let call = b.ins().call(r, &[value]);
        let status = b.inst_results(call)[0];
        b.ins().return_(&[status]);
        b.seal_all_blocks();
        b.finalize(m.target_config());
    }
    println!("{}", ctx.func.display());
    m.define_function(main, &mut ctx)?;
    std::fs::write("probe.o", m.finish().emit()?)?;
    Ok(())
}
