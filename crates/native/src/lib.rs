#![forbid(unsafe_code)]

mod placement;
use cranelift_codegen::{
    CodegenError,
    ir::{
        AbiParam, InstBuilder, MemFlagsData, StackSlot, StackSlotData, StackSlotKind, Value,
        condcodes::{FloatCC, IntCC},
        types::{F64, I8, I32, I64},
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
    CompileError, Kind, Layout, MathFn, StdFn, Type,
    mir::{Exit, Function, Instruction, Local, Op, Program},
};
use placement::Placement;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub const SUPPORT: &[u8] = include_bytes!("support.c");
pub const RUNTIME: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/libkurumi.a"));

struct Symbols {
    functions: Vec<FuncId>,
    thunks: std::collections::BTreeMap<usize, FuncId>,
    is_closure: Vec<bool>,
    print: FuncId,
    print_int: FuncId,
    print_float: FuncId,
    print_bool: FuncId,
    write_bytes: FuncId,
    write_int: FuncId,
    write_float: FuncId,
    write_bool: FuncId,
    flush: FuncId,
    int_str_len: FuncId,
    int_to_str: FuncId,
    float_str_len: FuncId,
    float_to_str: FuncId,
    parse_int: FuncId,
    parse_float: FuncId,
    float_to_int: FuncId,
    math_unary: FuncId,
    math_binary: FuncId,
    list_new: FuncId,
    list_len: FuncId,
    list_push: FuncId,
    list_get: FuncId,
    list_get_opt: FuncId,
    list_set: FuncId,
    list_pop: FuncId,
    list_insert: FuncId,
    list_remove: FuncId,
    list_clear: FuncId,
    list_contains: FuncId,
    list_join: FuncId,
    map_new: FuncId,
    map_len: FuncId,
    map_clear: FuncId,
    map_contains: FuncId,
    map_insert: FuncId,
    map_get: FuncId,
    map_remove: FuncId,
    map_keys: FuncId,
    str_len: FuncId,
    str_contains: FuncId,
    str_starts_with: FuncId,
    str_ends_with: FuncId,
    str_trim: FuncId,
    str_case: FuncId,
    str_replace: FuncId,
    str_split: FuncId,
    str_repeat: FuncId,
    str_find: FuncId,
    str_substring: FuncId,
    env_args: FuncId,
    env_get: FuncId,
    env_set: FuncId,
    env_remove: FuncId,
    env_current_dir: FuncId,
    env_home_dir: FuncId,
    env_exit: FuncId,
    path_join: FuncId,
    path_part: FuncId,
    path_is_abs: FuncId,
    path_normalize: FuncId,
    path_canonicalize: FuncId,
    fs_read_text: FuncId,
    fs_write_text: FuncId,
    fs_stat: FuncId,
    fs_list_dir: FuncId,
    fs_dir_op: FuncId,
    fs_two_path_op: FuncId,
    time_sleep_ms: FuncId,
    time_now: FuncId,
    time_format_utc: FuncId,
    rand_next_int: FuncId,
    rand_int_range: FuncId,
    rand_float01: FuncId,
    rand_seed: FuncId,
    process_exec: FuncId,
    process_output_full: FuncId,
    crypto_bytes_hex: FuncId,
    crypto_int_range: FuncId,
    bridge_open: FuncId,
    bridge_close: FuncId,
    bridge_call: FuncId,
    json_is_valid: FuncId,
    json_escape: FuncId,
    json_minify: FuncId,
    json_get: FuncId,
    closure_env: FuncId,
    closure_load: FuncId,
    bytes_empty: FuncId,
    bytes_from_list: FuncId,
    bytes_to_list: FuncId,
    bytes_clone: FuncId,
    bytes_to_utf8: FuncId,
    bytes_len: FuncId,
    bytes_at: FuncId,
    bytes_get_opt: FuncId,
    bytes_slice: FuncId,
    digest: FuncId,
    secure_eq: FuncId,
    standard: FuncId,
    enc_encode: FuncId,
    enc_decode: FuncId,
    crypto_bytes: FuncId,
    fs_read_bytes: FuncId,
    fs_write_bytes: FuncId,
    task_new: FuncId,
    task_sleep: FuncId,
    task_yield: FuncId,
    task_state: FuncId,
    task_save_frame: FuncId,
    task_load_local: FuncId,
    task_child: FuncId,
    task_poll: FuncId,
    task_take_result: FuncId,
    task_complete: FuncId,
    task_cancel: FuncId,
    task_is_done: FuncId,
    task_block_on: FuncId,
    check_stack: FuncId,
    read_line: FuncId,
    copy_free: FuncId,
    fail: FuncId,
    fail_msg: FuncId,
    equal: FuncId,
    enter: FuncId,
    leave: FuncId,
    fatal: FuncId,
    words: FuncId,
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
    let placements = program
        .functions
        .iter()
        .map(|f| Placement::new(f, &program.layouts))
        .collect::<std::result::Result<Vec<_>, _>>()?;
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
    // The fault reporter walks source bases in descending order. A zero
    // base always terminates the search. No code or paths are interpolated.
    if program.sources.len() > 1 {
        let mut table = Vec::new();
        for (base, path) in program.sources.iter().rev() {
            table.extend_from_slice(&(*base as u64).to_le_bytes());
            table.extend_from_slice(path.as_bytes());
            table.push(0);
        }
        let mut data = DataDescription::new();
        data.define(table.into());
        let id = module.declare_data("kr_sources_v1", Linkage::Export, false, false)?;
        module.define_data(id, &data)?;
    }
    let math_unary = {
        let mut sig = module.make_signature();
        sig.params.resize(2, AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        module.declare_function("kr_math_unary_v1", Linkage::Import, &sig)?
    };
    let math_binary = {
        let mut sig = module.make_signature();
        sig.params.resize(3, AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        module.declare_function("kr_math_binary_v1", Linkage::Import, &sig)?
    };
    let list_len = {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        module.declare_function("kr_list_len_v1", Linkage::Import, &sig)?
    };
    let map_len = {
        let mut sig = module.make_signature();
        sig.params.resize(1, AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        module.declare_function("kr_map_len_v1", Linkage::Import, &sig)?
    };
    let str_len = {
        let mut sig = module.make_signature();
        sig.params.resize(2, AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        module.declare_function("kr_str_len_v1", Linkage::Import, &sig)?
    };
    let time_now = {
        let mut sig = module.make_signature();
        sig.params.resize(1, AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        module.declare_function("kr_time_now_v1", Linkage::Import, &sig)?
    };
    let rand_float01 = {
        let mut sig = module.make_signature();
        sig.returns.push(AbiParam::new(I64));
        module.declare_function("kr_rand_float01_v1", Linkage::Import, &sig)?
    };
    let rand_next_int = {
        let mut sig = module.make_signature();
        sig.returns.push(AbiParam::new(I64));
        module.declare_function("kr_rand_next_int_v1", Linkage::Import, &sig)?
    };
    let task_state = {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        module.declare_function("kr_task_state_v1", Linkage::Import, &sig)?
    };
    let task_child = {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        module.declare_function("kr_task_child_v1", Linkage::Import, &sig)?
    };
    let task_cancel = {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        module.declare_function("kr_task_cancel_v1", Linkage::Import, &sig)?
    };
    let task_is_done = {
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I64));
        module.declare_function("kr_task_is_done_v1", Linkage::Import, &sig)?
    };
    let mut import = |name: &str, count: usize| -> Result<FuncId> {
        let mut sig = module.make_signature();
        sig.params.resize(count, AbiParam::new(I64));
        sig.returns.push(AbiParam::new(I32));
        Ok(module.declare_function(name, Linkage::Import, &sig)?)
    };
    let mut ids = Symbols {
        print: import("kr_print_v1", 4)?,
        print_int: import("kr_print_int_v1", 3)?,
        print_float: import("kr_print_float_v1", 3)?,
        print_bool: import("kr_print_bool_v1", 3)?,
        write_bytes: import("kr_write_bytes_v1", 2)?,
        write_int: import("kr_write_int_v1", 1)?,
        write_float: import("kr_write_float_v1", 1)?,
        write_bool: import("kr_write_bool_v1", 1)?,
        flush: import("kr_flush_v1", 0)?,
        int_str_len: import("kr_int_str_len_v1", 1)?,
        int_to_str: import("kr_int_to_str_v1", 2)?,
        float_str_len: import("kr_float_str_len_v1", 1)?,
        float_to_str: import("kr_float_to_str_v1", 2)?,
        parse_int: import("kr_parse_int_v1", 4)?,
        parse_float: import("kr_parse_float_v1", 4)?,
        float_to_int: import("kr_float_to_int_v1", 2)?,
        math_unary,
        math_binary,
        list_new: import("kr_list_new_v1", 4)?,
        list_len,
        list_push: import("kr_list_push_v1", 7)?,
        list_get: import("kr_list_get_v1", 8)?,
        list_get_opt: import("kr_list_get_opt_v1", 6)?,
        list_set: import("kr_list_set_v1", 8)?,
        list_pop: import("kr_list_pop_v1", 5)?,
        list_insert: import("kr_list_insert_v1", 8)?,
        list_remove: import("kr_list_remove_v1", 8)?,
        list_clear: import("kr_list_clear_v1", 2)?,
        list_contains: import("kr_list_contains_v1", 3)?,
        list_join: import("kr_list_join_v1", 6)?,
        map_new: import("kr_map_new_v1", 4)?,
        map_len,
        map_clear: import("kr_map_clear_v1", 3)?,
        map_contains: import("kr_map_contains_v1", 3)?,
        map_insert: import("kr_map_insert_v1", 10)?,
        map_get: import("kr_map_get_v1", 7)?,
        map_remove: import("kr_map_remove_v1", 7)?,
        map_keys: import("kr_map_keys_v1", 6)?,
        str_len,
        str_contains: import("kr_str_contains_v1", 4)?,
        str_starts_with: import("kr_str_starts_with_v1", 4)?,
        str_ends_with: import("kr_str_ends_with_v1", 4)?,
        str_trim: import("kr_str_trim_v1", 6)?,
        str_case: import("kr_str_case_v1", 6)?,
        str_replace: import("kr_str_replace_v1", 7)?,
        str_split: import("kr_str_split_v1", 6)?,
        str_repeat: import("kr_str_repeat_v1", 6)?,
        str_find: import("kr_str_find_v1", 5)?,
        str_substring: import("kr_str_substring_v1", 7)?,
        env_args: import("kr_env_args_v1", 4)?,
        env_get: import("kr_env_get_v1", 6)?,
        env_set: import("kr_env_set_v1", 7)?,
        env_remove: import("kr_env_remove_v1", 6)?,
        env_current_dir: import("kr_env_current_dir_v1", 5)?,
        env_home_dir: import("kr_env_home_dir_v1", 5)?,
        env_exit: import("kr_env_exit_v1", 1)?,
        path_join: import("kr_path_join_v1", 6)?,
        path_part: import("kr_path_part_v1", 7)?,
        path_is_abs: import("kr_path_is_abs_v1", 1)?,
        path_normalize: import("kr_path_normalize_v1", 5)?,
        path_canonicalize: import("kr_path_canonicalize_v1", 6)?,
        fs_read_text: import("kr_fs_read_text_v1", 6)?,
        fs_write_text: import("kr_fs_write_text_v1", 8)?,
        fs_stat: import("kr_fs_stat_v1", 2)?,
        fs_list_dir: import("kr_fs_list_dir_v1", 6)?,
        fs_dir_op: import("kr_fs_dir_op_v1", 7)?,
        fs_two_path_op: import("kr_fs_two_path_op_v1", 8)?,
        time_sleep_ms: import("kr_time_sleep_ms_v1", 1)?,
        time_now,
        time_format_utc: import("kr_time_format_utc_v1", 5)?,
        rand_next_int,
        rand_int_range: import("kr_rand_int_range_v1", 6)?,
        rand_float01,
        rand_seed: import("kr_rand_seed_v1", 1)?,
        process_exec: import("kr_process_exec_v1", 8)?,
        process_output_full: import("kr_process_capture_v1", 10)?,
        crypto_bytes_hex: import("kr_crypto_bytes_hex_v1", 6)?,
        crypto_int_range: import("kr_crypto_int_range_v1", 7)?,
        bridge_open: import("kr_bridge_open_v1", 6)?,
        bridge_close: import("kr_bridge_close_v1", 6)?,
        bridge_call: import("kr_bridge_call_v1", 11)?,
        json_is_valid: import("kr_json_is_valid_v1", 1)?,
        json_escape: import("kr_json_escape_v1", 5)?,
        json_minify: import("kr_json_minify_v1", 6)?,
        json_get: import("kr_json_get_v1", 8)?,
        closure_env: import("kr_closure_env_v1", 8)?,
        closure_load: import("kr_closure_load_v1", 7)?,
        bytes_empty: import("kr_bytes_empty_v1", 4)?,
        bytes_from_list: import("kr_bytes_from_list_v1", 6)?,
        bytes_to_list: import("kr_bytes_to_list_v1", 5)?,
        bytes_clone: import("kr_bytes_clone_v1", 5)?,
        bytes_to_utf8: import("kr_bytes_to_utf8_v1", 6)?,
        bytes_len: import("kr_bytes_len_v1", 1)?,
        bytes_at: import("kr_bytes_at_v1", 4)?,
        bytes_get_opt: import("kr_bytes_get_opt_v1", 3)?,
        bytes_slice: import("kr_bytes_slice_v1", 7)?,
        digest: import("kr_digest_v1", 5)?,
        secure_eq: import("kr_secure_eq_v1", 2)?,
        standard: import("kr_standard_v1", 7)?,
        enc_encode: import("kr_enc_encode_v1", 6)?,
        enc_decode: import("kr_enc_decode_v1", 7)?,
        crypto_bytes: import("kr_crypto_bytes_v1", 6)?,
        fs_read_bytes: import("kr_fs_read_bytes_v1", 6)?,
        fs_write_bytes: import("kr_fs_write_bytes_v1", 7)?,
        task_new: import("kr_task_new_v1", 7)?,
        task_sleep: import("kr_task_sleep_v1", 5)?,
        task_yield: import("kr_task_yield_v1", 4)?,
        task_state,
        task_save_frame: import("kr_task_save_frame_v1", 7)?,
        task_load_local: import("kr_task_load_local_v1", 7)?,
        task_child,
        task_poll: import("kr_task_poll_v1", 3)?,
        task_take_result: import("kr_task_take_result_v1", 5)?,
        task_complete: import("kr_task_complete_v1", 5)?,
        task_cancel,
        task_is_done,
        task_block_on: import("kr_task_block_on_v1", 2)?,
        check_stack: import("kr_check_stack_v1", 3)?,
        read_line: import("kr_read_line_v1", 2)?,
        copy_free: import("kr_copy_free_v1", 3)?,
        fail: import("kr_fail_v1", 3)?,
        fail_msg: import("kr_fail_msg_v1", 4)?,
        equal: import("kr_equal_v1", 4)?,
        enter: import("kr_enter_v1", 3)?,
        fatal: import("kr_fatal_v1", 1)?,
        words: import("kr_words_v1", 3)?,
        leave: import("kr_leave_v1", 2)?,
        alloc: import("kr_alloc_v1", 5)?,
        copy: import("kr_copy_v1", 5)?,
        functions: Vec::new(),
        thunks: std::collections::BTreeMap::new(),
        is_closure: program.functions.iter().map(|f| f.is_closure).collect(),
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
        if f.result.aggregate().is_some() {
            sig.params.push(AbiParam::new(I64));
        }
        sig.returns.push(AbiParam::new(I32));
        let id = if i == program.entry && !program.async_entry {
            module.declare_function("kr_main_v1", Linkage::Export, &sig)?
        } else {
            module.declare_function(&format!("kr_fn_v2_{i}"), Linkage::Local, &sig)?
        };
        ids.functions.push(id);
    }

    // Collect non-closure functions referenced via Op::FnRef and emit thin (ctx, _env, ...) -> target(ctx, ...) thunks.
    let mut needed_thunks = std::collections::BTreeSet::new();
    for f in &program.functions {
        for blk in &f.blocks {
            for inst in &blk.instructions {
                if let Op::FnRef(target) = inst.op
                    && !program.functions[target].is_closure
                {
                    needed_thunks.insert(target);
                }
            }
        }
    }
    let mut ctx = module.make_context();
    let mut builders = FunctionBuilderContext::new();
    for target in needed_thunks {
        let f = &program.functions[target];
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64)); // context
        sig.params.push(AbiParam::new(I64)); // ignored env_ptr
        for &ty in &f.locals[..f.arity] {
            for &part in parts(ty) {
                sig.params.push(AbiParam::new(part));
            }
        }
        sig.params.push(AbiParam::new(I64)); // result address
        if f.result.aggregate().is_some() {
            sig.params.push(AbiParam::new(I64));
        }
        sig.returns.push(AbiParam::new(I32));
        let thunk_id =
            module.declare_function(&format!("kr_thunk_v1_{target}"), Linkage::Local, &sig)?;
        ids.thunks.insert(target, thunk_id);

        ctx.func.signature = sig;
        let mut b = FunctionBuilder::new(&mut ctx.func, &mut builders);
        let entry_blk = b.create_block();
        b.append_block_params_for_function_params(entry_blk);
        b.switch_to_block(entry_blk);
        let p = b.block_params(entry_blk).to_vec();
        let mut forwarded = Vec::with_capacity(p.len() - 1);
        forwarded.push(p[0]); // context
        forwarded.extend_from_slice(&p[2..]); // skip _env
        let target_ref = module.declare_func_in_func(ids.functions[target], b.func);
        let call = b.ins().call(target_ref, &forwarded);
        let status = b.inst_results(call)[0];
        b.ins().return_(&[status]);
        b.seal_all_blocks();
        b.finalize(module.target_config());
        module.define_function(thunk_id, &mut ctx)?;
        module.clear_context(&mut ctx);
    }
    for ((f, &id), placement) in program.functions.iter().zip(&ids.functions).zip(placements) {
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
        let plans = f.root_plan(&program.layouts)?;
        let count = placement.roots();
        let frame = b.create_sized_stack_slot(StackSlotData::new(
            StackSlotKind::ExplicitSlot,
            placement.bytes(),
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
            placement,
            layouts: &program.layouts,
            base,
            has_roots: count != 0,
        };
        if count != 0 {
            let n = emitter.b.ins().iconst(I64, count as i64);
            let status = emitter.call(ids.enter, &[context, base, n]);
            emitter.frame_status(status, None);
        }
        // Controlled stack exhaustion check (E3.1): verify remaining stack headroom
        // before descending into user code while preserving inline probestack & OS guard pages.
        {
            let fn_pos = f
                .blocks
                .first()
                .and_then(|blk| blk.instructions.first())
                .map_or(0, |inst| inst.span.start as i64);
            let at = emitter.b.ins().iconst(I64, fn_pos);
            let stk_status = emitter.call(ids.check_stack, &[context, base, at]);
            emitter.propagate(stk_status);
        }
        if let Type::Result(i) = f.result {
            // Registration cleared the managed range before any safepoint.
            let scalars = emitter.addr(f.arity, 0, 0);
            emitter.words(scalars, None, program.layouts[i].width[0]);
        }
        let mut arg = 1;
        for (local, &ty) in f.locals[..f.arity].iter().enumerate() {
            if ty.aggregate().is_some() {
                for (part, n) in ty.width(&program.layouts).into_iter().enumerate() {
                    if n != 0 {
                        let to = emitter.addr(local, part, 0);
                        emitter.words(to, Some(params[arg + part]), n);
                    }
                }
                arg += 2;
            } else if ty != Type::Unit {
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
                    if let Some(x) = result
                        && f.result.aggregate().is_some()
                    {
                        let addresses = [params[params.len() - 2], output];
                        for (part, n) in f.result.width(&program.layouts).into_iter().enumerate() {
                            if n != 0 {
                                let from = emitter.addr(x, part, 0);
                                emitter.words(addresses[part], Some(from), n);
                            }
                        }
                        if emitter.has_roots {
                            let status = emitter.call(ids.leave, &[context, base]);
                            emitter.frame_status(status, Some(addresses));
                        }
                        let ok = emitter.b.ins().iconst(I32, 0);
                        emitter.b.ins().return_(&[ok]);
                        continue;
                    }
                    let value = result
                        .filter(|_| f.result != Type::Unit)
                        .map(|local| emitter.load(local));
                    // Leave cannot collect. Publish only after successful cleanup.
                    if emitter.has_roots {
                        let status = emitter.call(ids.leave, &[context, base]);
                        emitter.frame_status(status, None);
                    }
                    if let Some(v) = value {
                        emitter.b.ins().store(MemFlagsData::new(), v, output, 0);
                    }
                    let ok = emitter.b.ins().iconst(I32, 0);
                    emitter.b.ins().return_(&[ok]);
                }
                Exit::Fail(msg, span) => {
                    let (ptr, len) = emitter.string(msg);
                    let pos = emitter.b.ins().iconst(I64, span.start as i64);
                    let code = emitter.call(ids.fail_msg, &[context, ptr, len, pos]);
                    if emitter.has_roots {
                        let cleanup = emitter.call(ids.leave, &[context, base]);
                        emitter.frame_status(cleanup, None);
                    }
                    emitter.b.ins().return_(&[code]);
                }
            }
        }
        emitter.b.seal_all_blocks();
        emitter.b.finalize(emitter.module.target_config());
        module.define_function(id, &mut ctx)?;
        module.clear_context(&mut ctx);
    }
    if program.async_entry {
        // Exported kr_main_v1(ctx, _out) -> i32 wrapper that instantiates async main's root Task<()>
        // rooted in a 1-slot GC Frame and drives it to completion on the single-threaded executor.
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(I64)); // ctx
        sig.params.push(AbiParam::new(I64)); // out (unused)
        sig.returns.push(AbiParam::new(I32));
        let main_id = module.declare_function("kr_main_v1", Linkage::Export, &sig)?;
        ctx.func.signature = sig;
        let mut b = FunctionBuilder::new(&mut ctx.func, &mut builders);
        let entry_blk = b.create_block();
        let ok_enter = b.create_block();
        let ok_ctor = b.create_block();
        let exit_err = b.create_block();
        b.append_block_params_for_function_params(entry_blk);
        b.append_block_param(exit_err, I32);
        b.switch_to_block(entry_blk);

        let params = b.block_params(entry_blk).to_vec();
        let context = params[0];
        // Frame: 16-byte header + 1 managed root slot = 24 bytes.
        let frame =
            b.create_sized_stack_slot(StackSlotData::new(StackSlotKind::ExplicitSlot, 24, 3));
        let base = b.ins().stack_addr(I64, frame, 0);
        let slot0_addr = b.ins().stack_addr(I64, frame, 16);

        let enter_ref = module.declare_func_in_func(ids.enter, b.func);
        let one = b.ins().iconst(I64, 1);
        let st_enter = b.ins().call(enter_ref, &[context, base, one]);
        let st_enter_val = b.inst_results(st_enter)[0];
        let zero32 = b.ins().iconst(I32, 0);
        let ok1 = b.ins().icmp(IntCC::Equal, st_enter_val, zero32);
        b.ins()
            .brif(ok1, ok_enter, &[], exit_err, &[st_enter_val.into()]);

        b.switch_to_block(ok_enter);
        let ctor_ref = module.declare_func_in_func(ids.functions[program.entry], b.func);
        let st_ctor = b.ins().call(ctor_ref, &[context, slot0_addr]);
        let st_ctor_val = b.inst_results(st_ctor)[0];
        let ok2 = b.ins().icmp(IntCC::Equal, st_ctor_val, zero32);
        b.ins()
            .brif(ok2, ok_ctor, &[], exit_err, &[st_ctor_val.into()]);

        b.switch_to_block(ok_ctor);
        let root_task = b.ins().load(I64, MemFlagsData::trusted(), slot0_addr, 0);
        let block_on_ref = module.declare_func_in_func(ids.task_block_on, b.func);
        let st_run = b.ins().call(block_on_ref, &[context, root_task]);
        let st_run_val = b.inst_results(st_run)[0];
        let leave_ref = module.declare_func_in_func(ids.leave, b.func);
        let _ = b.ins().call(leave_ref, &[context, base]);
        b.ins().return_(&[st_run_val]);

        b.switch_to_block(exit_err);
        let err_code = b.block_params(exit_err)[0];
        let leave_ref2 = module.declare_func_in_func(ids.leave, b.func);
        let _ = b.ins().call(leave_ref2, &[context, base]);
        b.ins().return_(&[err_code]);

        b.seal_all_blocks();
        b.finalize(module.target_config());
        module.define_function(main_id, &mut ctx)?;
        module.clear_context(&mut ctx);
    }
    Ok(module.finish().emit()?)
}

fn parts(ty: Type) -> &'static [cranelift_codegen::ir::Type] {
    match ty {
        Type::Unit | Type::Param(_) => &[],
        Type::Struct(_)
        | Type::Enum(_)
        | Type::Tuple(_)
        | Type::Option(_)
        | Type::Result(_)
        | Type::Fn(_) => &[I64, I64],
        Type::Int
        | Type::Str
        | Type::Bytes
        | Type::List(_)
        | Type::Array(..)
        | Type::Map(_)
        | Type::Set(_)
        | Type::Task(_) => &[I64],
        Type::Float => &[F64],
        Type::Bool => &[I8],
    }
}

enum Failure {
    Allocation(Value, usize),
    Overflow(usize),
    ZeroDivisor(usize),
    Propagate(Value),
}

struct Emitter<'a, 'b> {
    b: FunctionBuilder<'a>,
    module: &'b mut ObjectModule,
    ids: &'b Symbols,
    frame: StackSlot,
    placement: Placement,
    layouts: &'b [Layout],
    base: Value,
    has_roots: bool,
    context: Value,
    f: &'b Function,
}

impl Emitter<'_, '_> {
    fn offset(&self, x: Local) -> i32 {
        self.placement.offset(
            x,
            usize::from(matches!(
                self.f.locals[x],
                Type::Str
                    | Type::Bytes
                    | Type::List(_)
                    | Type::Array(..)
                    | Type::Map(_)
                    | Type::Set(_)
                    | Type::Task(_)
            )),
        )
    }
    fn addr(&mut self, x: Local, part: usize, word: usize) -> Value {
        let offset = self.placement.offset(x, part) + (word * 8) as i32;
        self.b.ins().stack_addr(I64, self.frame, offset)
    }
    fn words(&mut self, to: Value, from: Option<Value>, n: usize) {
        if n == 0 {
            return;
        }
        let src = from.unwrap_or_else(|| self.b.ins().iconst(I64, 0));
        let len = self.b.ins().iconst(I64, n as i64);
        self.call(self.ids.words, &[to, src, len]);
    }
    fn transfer(&mut self, src: Local, from: [usize; 2], dest: Local, to: [usize; 2], ty: Type) {
        for (part, n) in ty.width(self.layouts).into_iter().enumerate() {
            if n == 0 {
                continue;
            }
            let source = self.addr(src, part, from[part]);
            let target = self.addr(dest, part, to[part]);
            if ty == Type::Bool {
                let v = if self.f.locals[src] == Type::Bool {
                    let b = self.load(src);
                    self.b.ins().uextend(I64, b)
                } else {
                    self.b.ins().load(I64, MemFlagsData::new(), source, 0)
                };
                if self.f.locals[dest] == Type::Bool {
                    let b = self.b.ins().ireduce(I8, v);
                    self.store(dest, b);
                } else {
                    self.b.ins().store(MemFlagsData::new(), v, target, 0);
                }
            } else {
                self.words(target, Some(source), n);
            }
        }
    }
    fn range_args(&mut self, x: Local, output: bool, values: &mut Vec<Value>) {
        for (part, n) in self.f.locals[x].width(self.layouts).into_iter().enumerate() {
            if n == 0 {
                values.push(self.b.ins().iconst(I64, 0));
            } else {
                let addr = self.addr(x, part, 0);
                if output {
                    self.words(addr, None, n);
                }
                values.push(addr);
            }
        }
    }
    fn elem_src_addrs(&mut self, local: Local) -> (Value, Value, Value, Value) {
        let ty = self.f.locals[local];
        let [sw, mw] = ty.width(self.layouts);
        let sw_v = self.b.ins().iconst(I64, sw as i64);
        let mw_v = self.b.ins().iconst(I64, mw as i64);
        let s_addr = if sw == 0 {
            self.b.ins().iconst(I64, 0)
        } else if ty == Type::Bool {
            let b = self.load(local);
            let ext = self.b.ins().uextend(I64, b);
            let slot = self.b.create_sized_stack_slot(StackSlotData::new(
                StackSlotKind::ExplicitSlot,
                8,
                3,
            ));
            self.b.ins().stack_store(I64, ext, slot, 0);
            self.b.ins().stack_addr(I64, slot, 0)
        } else {
            self.addr(local, 0, 0)
        };
        let m_addr = if mw == 0 {
            self.b.ins().iconst(I64, 0)
        } else {
            self.addr(local, 1, 0)
        };
        (sw_v, mw_v, s_addr, m_addr)
    }
    fn elem_dst_addrs(
        &mut self,
        dest: Local,
        word_offset_s: usize,
    ) -> (Value, Value, Value, Value, Option<StackSlot>) {
        let ty = if word_offset_s == 0 {
            self.f.locals[dest]
        } else {
            let Type::Option(opt) = self.f.locals[dest] else {
                unreachable!("Option destination")
            };
            self.layouts[opt].fields[0].ty
        };
        let [sw, mw] = ty.width(self.layouts);
        let sw_v = self.b.ins().iconst(I64, sw as i64);
        let mw_v = self.b.ins().iconst(I64, mw as i64);
        let mut bool_slot = None;
        let s_addr = if sw == 0 {
            self.b.ins().iconst(I64, 0)
        } else if ty == Type::Bool && word_offset_s == 0 {
            let slot = self.b.create_sized_stack_slot(StackSlotData::new(
                StackSlotKind::ExplicitSlot,
                8,
                3,
            ));
            bool_slot = Some(slot);
            self.b.ins().stack_addr(I64, slot, 0)
        } else {
            self.addr(dest, 0, word_offset_s)
        };
        let m_addr = if mw == 0 {
            self.b.ins().iconst(I64, 0)
        } else {
            self.addr(dest, 1, 0)
        };
        (sw_v, mw_v, s_addr, m_addr, bool_slot)
    }
    fn load(&mut self, local: Local) -> Value {
        let ty = parts(self.f.locals[local])[0];
        let offset = self.offset(local);
        self.b.ins().stack_load(I64, ty, self.frame, offset)
    }
    fn store(&mut self, local: Local, value: Value) {
        let offset = self.offset(local);
        self.b.ins().stack_store(I64, value, self.frame, offset);
    }
    fn clear(&mut self, dead: &[Local]) {
        for &x in dead {
            let n = self.f.locals[x].width(self.layouts)[1];
            if n == 1 {
                let zero = self.b.ins().iconst(I64, 0);
                let offset = self.placement.offset(x, 1);
                self.b.ins().stack_store(I64, zero, self.frame, offset);
            } else if n > 1 {
                let dest = self.addr(x, 1, 0);
                self.words(dest, None, n);
            }
        }
    }
    fn string(&mut self, local: Local) -> (Value, Value) {
        let header = self.load(local);
        let len = self.b.ins().load(I64, MemFlagsData::new(), header, 8);
        (self.b.ins().iadd_imm_s(header, 16), len)
    }
    fn allocate(&mut self, dest: Local, len: Value, at: usize) -> Value {
        self.clear(&[dest]);
        let offset = self.offset(dest);
        let index = self.b.ins().iconst(I64, i64::from((offset - 16) / 8));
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
    fn allocate_managed_slot(&mut self, dest: Local, word: usize, len: Value, at: usize) -> Value {
        let offset = self.placement.offset(dest, 1) + (word * 8) as i32;
        let zero = self.b.ins().iconst(I64, 0);
        self.b.ins().stack_store(I64, zero, self.frame, offset);
        let index = self.b.ins().iconst(I64, i64::from((offset - 16) / 8));
        let align = self.b.ins().iconst(I64, 1);
        let status = self.call(
            self.ids.alloc,
            &[self.context, self.base, index, len, align],
        );
        let failed = self.b.ins().icmp_imm_s(IntCC::NotEqual, status, 0);
        self.guard(failed, Failure::Allocation(status, at));
        let header = self.b.ins().stack_load(I64, I64, self.frame, offset);
        self.b.ins().iadd_imm_s(header, 16)
    }
    fn emit_static_str_into_slot(
        &mut self,
        dest: Local,
        word: usize,
        text: &str,
        at: usize,
    ) -> Result<()> {
        let mut data = DataDescription::new();
        data.define(if text.is_empty() {
            Box::new([0])
        } else {
            text.as_bytes().into()
        });
        let id = self.module.declare_anonymous_data(false, false)?;
        self.module.define_data(id, &data)?;
        let global = self.module.declare_data_in_func(id, self.b.func);
        let len = self.b.ins().iconst(I64, text.len() as i64);
        let out = self.allocate_managed_slot(dest, word, len, at);
        let src = self.b.ins().symbol_value(I64, global);
        let zero = self.b.ins().iconst(I64, 0);
        self.call(self.ids.copy, &[out, src, len, src, zero]);
        Ok(())
    }
    fn emit_io_unit_result(
        &mut self,
        dest: Local,
        status: Value,
        err_msg: &str,
        at: usize,
    ) -> Result<()> {
        let failed = self.b.ins().icmp_imm_s(IntCC::NotEqual, status, 0);
        let err_block = self.b.create_block();
        let ok_block = self.b.create_block();
        let done_block = self.b.create_block();
        self.b.ins().brif(failed, err_block, &[], ok_block, &[]);

        self.b.switch_to_block(ok_block);
        let zero = self.b.ins().iconst(I64, 0);
        let tag_off = self.placement.offset(dest, 0);
        self.b.ins().stack_store(I64, zero, self.frame, tag_off);
        self.b.ins().stack_store(I64, zero, self.frame, tag_off + 8);
        let msg_off = self.placement.offset(dest, 1);
        self.b.ins().stack_store(I64, zero, self.frame, msg_off);
        self.b.ins().jump(done_block, &[]);

        self.b.switch_to_block(err_block);
        self.emit_static_str_into_slot(dest, 0, err_msg, at)?;
        let one = self.b.ins().iconst(I64, 1);
        let code = self.b.ins().sextend(I64, status);
        self.b.ins().stack_store(I64, one, self.frame, tag_off);
        self.b.ins().stack_store(I64, code, self.frame, tag_off + 8);
        self.b.ins().jump(done_block, &[]);

        self.b.switch_to_block(done_block);
        Ok(())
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
            Failure::Propagate(status) => {
                // A generated callee already detached before returning 71.
                let fatal = self.b.ins().icmp_imm_s(IntCC::Equal, status, 71);
                let terminal = self.b.create_block();
                let controlled = self.b.create_block();
                self.b.ins().brif(fatal, terminal, &[], controlled, &[]);
                self.b.switch_to_block(terminal);
                self.b.ins().return_(&[status]);
                self.b.switch_to_block(controlled);
                status
            }
            Failure::Allocation(status, at) => {
                let invalid = self.b.ins().icmp_imm_s(IntCC::NotEqual, status, 70);
                self.reject_if(invalid, None);
                let kind = self.b.ins().iconst(I64, 4);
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
        if self.has_roots {
            let cleanup = self.call(self.ids.leave, &[self.context, self.base]);
            self.frame_status(cleanup, None);
        }
        self.b.ins().return_(&[code]);
        self.b.switch_to_block(ok);
    }
    fn reject_if(&mut self, failed: Value, rollback: Option<[Value; 2]>) {
        let fatal = self.b.create_block();
        let ok = self.b.create_block();
        self.b.ins().brif(failed, fatal, &[], ok, &[]);
        self.b.switch_to_block(fatal);
        if let Some(outputs) = rollback {
            // The chain is suspect. Only touch the saved caller ranges before detaching.
            for (output, count) in outputs.into_iter().zip(self.f.result.width(self.layouts)) {
                self.words(output, None, count);
            }
        }
        let status = self.call(self.ids.fatal, &[self.context]);
        self.b.ins().return_(&[status]);
        self.b.switch_to_block(ok);
    }
    fn frame_status(&mut self, status: Value, rollback: Option<[Value; 2]>) {
        let failed = self.b.ins().icmp_imm_s(IntCC::NotEqual, status, 0);
        self.reject_if(failed, rollback);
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
            Op::Float(bits) => self.b.ins().f64const(f64::from_bits(*bits)),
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
            Op::Unit | Op::EndBorrow => return Ok(()),
            Op::Option(payload) => {
                let Type::Option(i) = self.f.locals[dest] else {
                    return Err("invalid Option".into());
                };
                if let Some(src) = payload {
                    let field = &self.layouts[i].fields[0];
                    self.transfer(*src, [0; 2], dest, field.offset, field.ty);
                    let one = self.b.ins().iconst(I64, 1);
                    self.store(dest, one);
                } else {
                    for (part, n) in self.layouts[i].width.into_iter().enumerate() {
                        if n != 0 {
                            let addr = self.addr(dest, part, 0);
                            self.words(addr, None, n);
                        }
                    }
                }
                return Ok(());
            }
            Op::Tag(src) => {
                let tag = self.load(*src);
                let invalid = self.b.ins().icmp_imm_u(IntCC::UnsignedGreaterThan, tag, 1);
                self.reject_if(invalid, None);
                self.b.ins().ireduce(I8, tag)
            }
            Op::EnumTag(src) => self.load(*src),
            Op::Enum { tag, payload } => {
                let Type::Enum(i) = self.f.locals[dest] else {
                    return Err("invalid Enum".into());
                };
                let layout = &self.layouts[i];
                let field = &layout.fields[*tag];
                let active = field.ty.width(self.layouts);
                for (part, capacity) in layout.width.into_iter().enumerate() {
                    let used = field.offset[part] + active[part];
                    if capacity > used {
                        let addr = self.addr(dest, part, used);
                        self.words(addr, None, capacity - used);
                    }
                }
                let tag_val = self.b.ins().iconst(I64, *tag as i64);
                self.store(dest, tag_val);
                if let Some(p) = payload {
                    self.transfer(*p, [0, 0], dest, [1, 0], field.ty);
                }
                return Ok(());
            }
            Op::Result { payload, .. } | Op::Propagate(payload) => {
                let Type::Result(i) = self.f.locals[dest] else {
                    return Err("invalid Result".into());
                };
                let error = !matches!(inst.op, Op::Result { error: false, .. });
                let from = if matches!(inst.op, Op::Propagate(_)) {
                    [1, 0]
                } else {
                    [0, 0]
                };
                let layout = &self.layouts[i];
                let field = &layout.fields[usize::from(error)];
                // The two variants share storage. Clear unused tails in both
                // ranges without polling between the tag and payload stores.
                let active = field.ty.width(self.layouts);
                for (part, capacity) in layout.width.into_iter().enumerate() {
                    let used = field.offset[part] + active[part];
                    if capacity > used {
                        let addr = self.addr(dest, part, used);
                        self.words(addr, None, capacity - used);
                    }
                }
                let tag = self.b.ins().iconst(I64, i64::from(error));
                self.store(dest, tag);
                self.transfer(*payload, from, dest, field.offset, field.ty);
                return Ok(());
            }
            Op::ResultPayload { source: src, .. }
            | Op::EnumPayload { source: src, .. }
            | Op::Payload(src) => {
                self.transfer(*src, [1, 0], dest, [0; 2], self.f.locals[dest]);
                return Ok(());
            }
            Op::Construct(values) => {
                let (Type::Struct(i) | Type::Tuple(i)) = self.f.locals[dest] else {
                    return Err("invalid constructor".into());
                };
                // Registered slots start null. A constructor has a fresh destination
                // and no safepoint between the first field store and completion.
                let scalars = self.layouts[i].width[0];
                if scalars != 0 {
                    let output = self.addr(dest, 0, 0);
                    self.words(output, None, scalars);
                }
                for (j, &src) in values.iter().enumerate() {
                    let field = &self.layouts[i].fields[j];
                    self.transfer(src, [0; 2], dest, field.offset, field.ty);
                }
                return Ok(());
            }
            Op::Project(src, index) => {
                let (Type::Struct(i) | Type::Tuple(i)) = self.f.locals[*src] else {
                    return Err("invalid projection".into());
                };
                let field = &self.layouts[i].fields[*index];
                self.transfer(*src, field.offset, dest, [0; 2], field.ty);
                return Ok(());
            }
            Op::Copy(src) | Op::Replace(src) => {
                if self.f.locals[dest].aggregate().is_some() {
                    self.transfer(*src, [0; 2], dest, [0; 2], self.f.locals[dest]);
                    return Ok(());
                }
                if self.f.locals[*src] == Type::Unit {
                    return Ok(());
                }
                self.load(*src)
            }
            Op::FnRef(target) => {
                let fid = if self.ids.is_closure[*target] {
                    self.ids.functions[*target]
                } else {
                    self.ids.thunks[target]
                };
                let fref = self.module.declare_func_in_func(fid, self.b.func);
                let addr = self.b.ins().func_addr(I64, fref);
                let s_dst = self.addr(dest, 0, 0);
                let m_dst = self.addr(dest, 1, 0);
                let zero = self.b.ins().iconst(I64, 0);
                self.b.ins().store(MemFlagsData::trusted(), addr, s_dst, 0);
                self.b.ins().store(MemFlagsData::trusted(), zero, m_dst, 0);
                return Ok(());
            }
            Op::TaskNew {
                poll_fn,
                frame_s,
                frame_m,
                res_s,
                res_m,
                args,
            } => {
                let fid = self.ids.functions[*poll_fn];
                let fref = self.module.declare_func_in_func(fid, self.b.func);
                let poll_addr = self.b.ins().func_addr(I64, fref);

                let mut init_s = 0usize;
                let mut init_m = 0usize;
                for &a in args {
                    let w = self.f.locals[a].width(self.layouts);
                    init_s += w[0];
                    init_m += w[1];
                }
                let zero = self.b.ins().iconst(I64, 0);
                let s_ptr = if init_s > 0 {
                    let slot = self.b.create_sized_stack_slot(StackSlotData::new(
                        StackSlotKind::ExplicitSlot,
                        (init_s * 8) as u32,
                        3,
                    ));
                    let base = self.b.ins().stack_addr(I64, slot, 0);
                    let mut off = 0usize;
                    for &a in args {
                        let ty = self.f.locals[a];
                        let w = ty.width(self.layouts);
                        if w[0] > 0 {
                            let dst_p = self.b.ins().iadd_imm_s(base, (off * 8) as i64);
                            if ty.aggregate().is_some() {
                                let src_p = self.addr(a, 0, 0);
                                self.words(dst_p, Some(src_p), w[0]);
                            } else {
                                let v = self.load(a);
                                let word = match ty {
                                    Type::Float => {
                                        self.b.ins().bitcast(I64, MemFlagsData::new(), v)
                                    }
                                    Type::Bool => self.b.ins().uextend(I64, v),
                                    _ => v,
                                };
                                self.b.ins().store(MemFlagsData::trusted(), word, dst_p, 0);
                            }
                            off += w[0];
                        }
                    }
                    base
                } else {
                    zero
                };
                let m_ptr = if init_m > 0 {
                    let slot = self.b.create_sized_stack_slot(StackSlotData::new(
                        StackSlotKind::ExplicitSlot,
                        (init_m * 8) as u32,
                        3,
                    ));
                    let base = self.b.ins().stack_addr(I64, slot, 0);
                    let mut off = 0usize;
                    for &a in args {
                        let ty = self.f.locals[a];
                        let w = ty.width(self.layouts);
                        if w[1] > 0 {
                            let dst_p = self.b.ins().iadd_imm_s(base, (off * 8) as i64);
                            if ty.aggregate().is_some() {
                                let src_p = self.addr(a, 1, 0);
                                self.words(dst_p, Some(src_p), w[1]);
                            } else {
                                let v = self.load(a);
                                self.b.ins().store(MemFlagsData::trusted(), v, dst_p, 0);
                            }
                            off += w[1];
                        }
                    }
                    base
                } else {
                    zero
                };
                // cfg[7] = { frame_s, frame_m, res_s, res_m, init_s, init_m, at }
                let cfg_slot = self.b.create_sized_stack_slot(StackSlotData::new(
                    StackSlotKind::ExplicitSlot,
                    56,
                    3,
                ));
                let cfg_ptr = self.b.ins().stack_addr(I64, cfg_slot, 0);
                let cfg_vals = [
                    *frame_s as i64,
                    *frame_m as i64,
                    *res_s as i64,
                    *res_m as i64,
                    init_s as i64,
                    init_m as i64,
                    inst.span.start as i64,
                ];
                for (ci, &cv) in cfg_vals.iter().enumerate() {
                    let v = self.b.ins().iconst(I64, cv);
                    self.b
                        .ins()
                        .store(MemFlagsData::trusted(), v, cfg_ptr, (ci * 8) as i32);
                }
                let dslot = i64::from((self.placement.offset(dest, 1) - 16) / 8);
                let idx = self.b.ins().iconst(I64, dslot);
                let status = self.call(
                    self.ids.task_new,
                    &[
                        self.context,
                        self.base,
                        idx,
                        poll_addr,
                        cfg_ptr,
                        s_ptr,
                        m_ptr,
                    ],
                );
                self.propagate(status);
                return Ok(());
            }
            Op::TaskState(task) => {
                let t = self.load(*task);
                let st = self.call(self.ids.task_state, &[t]);
                self.store(dest, st);
                return Ok(());
            }
            Op::TaskChild(task) => {
                let t = self.load(*task);
                let ch = self.call(self.ids.task_child, &[t]);
                self.store(dest, ch);
                return Ok(());
            }
            Op::TaskCancel(task) => {
                let t = self.load(*task);
                let r = self.call(self.ids.task_cancel, &[t]);
                let b = self.b.ins().ireduce(I8, r);
                self.store(dest, b);
                return Ok(());
            }
            Op::TaskIsDone(task) => {
                let t = self.load(*task);
                let r = self.call(self.ids.task_is_done, &[t]);
                let b = self.b.ins().ireduce(I8, r);
                self.store(dest, b);
                return Ok(());
            }
            Op::TaskPollChild(child) => {
                let c = self.load(*child);
                let out_slot = self.b.create_sized_stack_slot(StackSlotData::new(
                    StackSlotKind::ExplicitSlot,
                    8,
                    3,
                ));
                let out_ptr = self.b.ins().stack_addr(I64, out_slot, 0);
                let status = self.call(self.ids.task_poll, &[self.context, c, out_ptr]);
                self.propagate(status);
                let poll_res = self.b.ins().load(I64, MemFlagsData::trusted(), out_ptr, 0);
                self.store(dest, poll_res);
                return Ok(());
            }
            Op::TaskSave {
                task,
                state,
                child,
                locals,
            } => {
                let t = self.load(*task);
                let c = self.load(*child);
                let mut total_s = 0usize;
                let mut total_m = 0usize;
                for &(l, _, _) in locals {
                    let w = self.f.locals[l].width(self.layouts);
                    total_s += w[0];
                    total_m += w[1];
                }
                let zero = self.b.ins().iconst(I64, 0);
                let s_ptr = if total_s > 0 {
                    let slot = self.b.create_sized_stack_slot(StackSlotData::new(
                        StackSlotKind::ExplicitSlot,
                        (total_s * 8) as u32,
                        3,
                    ));
                    let base = self.b.ins().stack_addr(I64, slot, 0);
                    for &(l, s_off, _) in locals {
                        let ty = self.f.locals[l];
                        let w = ty.width(self.layouts);
                        if w[0] > 0 {
                            let dst_p = self.b.ins().iadd_imm_s(base, (s_off * 8) as i64);
                            if ty.aggregate().is_some() {
                                let src_p = self.addr(l, 0, 0);
                                self.words(dst_p, Some(src_p), w[0]);
                            } else {
                                let v = self.load(l);
                                let word = match ty {
                                    Type::Float => {
                                        self.b.ins().bitcast(I64, MemFlagsData::new(), v)
                                    }
                                    Type::Bool => self.b.ins().uextend(I64, v),
                                    _ => v,
                                };
                                self.b.ins().store(MemFlagsData::trusted(), word, dst_p, 0);
                            }
                        }
                    }
                    base
                } else {
                    zero
                };
                let m_ptr = if total_m > 0 {
                    let slot = self.b.create_sized_stack_slot(StackSlotData::new(
                        StackSlotKind::ExplicitSlot,
                        (total_m * 8) as u32,
                        3,
                    ));
                    let base = self.b.ins().stack_addr(I64, slot, 0);
                    for &(l, _, m_off) in locals {
                        let ty = self.f.locals[l];
                        let w = ty.width(self.layouts);
                        if w[1] > 0 {
                            let dst_p = self.b.ins().iadd_imm_s(base, (m_off * 8) as i64);
                            if ty.aggregate().is_some() {
                                let src_p = self.addr(l, 1, 0);
                                self.words(dst_p, Some(src_p), w[1]);
                            } else {
                                let v = self.load(l);
                                self.b.ins().store(MemFlagsData::trusted(), v, dst_p, 0);
                            }
                        }
                    }
                    base
                } else {
                    zero
                };
                let st_v = self.b.ins().iconst(I64, *state as i64);
                let sc = self.b.ins().iconst(I64, total_s as i64);
                let mc = self.b.ins().iconst(I64, total_m as i64);
                let status = self.call(
                    self.ids.task_save_frame,
                    &[t, st_v, c, s_ptr, sc, m_ptr, mc],
                );
                self.propagate(status);
                return Ok(());
            }
            Op::TaskLoadLocal {
                task,
                scalar_off,
                managed_off,
            } => {
                let t = self.load(*task);
                let ty = self.f.locals[dest];
                let w = ty.width(self.layouts);
                let zero = self.b.ins().iconst(I64, 0);
                let s_dst = if w[0] > 0 {
                    if ty.aggregate().is_some() {
                        self.addr(dest, 0, 0)
                    } else {
                        let off = self.offset(dest);
                        self.b.ins().stack_addr(I64, self.frame, off)
                    }
                } else {
                    zero
                };
                let m_dst = if w[1] > 0 {
                    if ty.aggregate().is_some() {
                        self.addr(dest, 1, 0)
                    } else {
                        let off = self.offset(dest);
                        self.b.ins().stack_addr(I64, self.frame, off)
                    }
                } else {
                    zero
                };
                let soff = self.b.ins().iconst(I64, *scalar_off as i64);
                let sc = self.b.ins().iconst(I64, w[0] as i64);
                let moff = self.b.ins().iconst(I64, *managed_off as i64);
                let mc = self.b.ins().iconst(I64, w[1] as i64);
                let status = self.call(
                    self.ids.task_load_local,
                    &[t, s_dst, soff, sc, m_dst, moff, mc],
                );
                self.propagate(status);
                return Ok(());
            }
            Op::TaskTakeResult(child) => {
                let c = self.load(*child);
                let ty = self.f.locals[dest];
                let w = ty.width(self.layouts);
                if w[0] > 0 || w[1] > 0 {
                    let zero = self.b.ins().iconst(I64, 0);
                    let s_dst = if w[0] > 0 {
                        if ty.aggregate().is_some() {
                            self.addr(dest, 0, 0)
                        } else {
                            let off = self.offset(dest);
                            self.b.ins().stack_addr(I64, self.frame, off)
                        }
                    } else {
                        zero
                    };
                    let m_dst = if w[1] > 0 {
                        if ty.aggregate().is_some() {
                            self.addr(dest, 1, 0)
                        } else {
                            let off = self.offset(dest);
                            self.b.ins().stack_addr(I64, self.frame, off)
                        }
                    } else {
                        zero
                    };
                    let sc = self.b.ins().iconst(I64, w[0] as i64);
                    let mc = self.b.ins().iconst(I64, w[1] as i64);
                    let status = self.call(self.ids.task_take_result, &[c, s_dst, sc, m_dst, mc]);
                    self.propagate(status);
                }
                return Ok(());
            }
            Op::TaskComplete { task, value } => {
                let t = self.load(*task);
                let zero = self.b.ins().iconst(I64, 0);
                let (s_src, sc, m_src, mc) = if let Some(val) = value {
                    let ty = self.f.locals[*val];
                    let w = ty.width(self.layouts);
                    let sp = if w[0] > 0 {
                        if ty.aggregate().is_some() {
                            self.addr(*val, 0, 0)
                        } else {
                            let off = self.offset(*val);
                            self.b.ins().stack_addr(I64, self.frame, off)
                        }
                    } else {
                        zero
                    };
                    let mp = if w[1] > 0 {
                        if ty.aggregate().is_some() {
                            self.addr(*val, 1, 0)
                        } else {
                            let off = self.offset(*val);
                            self.b.ins().stack_addr(I64, self.frame, off)
                        }
                    } else {
                        zero
                    };
                    (
                        sp,
                        self.b.ins().iconst(I64, w[0] as i64),
                        mp,
                        self.b.ins().iconst(I64, w[1] as i64),
                    )
                } else {
                    (zero, zero, zero, zero)
                };
                let status = self.call(self.ids.task_complete, &[t, s_src, sc, m_src, mc]);
                self.propagate(status);
                return Ok(());
            }
            Op::Closure(target, captures) => {
                let fid = self.ids.functions[*target];
                let fref = self.module.declare_func_in_func(fid, self.b.func);
                let addr = self.b.ins().func_addr(I64, fref);
                let s_dst = self.addr(dest, 0, 0);
                self.b.ins().store(MemFlagsData::trusted(), addr, s_dst, 0);

                let mut total_s = 0usize;
                let mut total_m = 0usize;
                for &cap in captures {
                    let w = self.f.locals[cap].width(self.layouts);
                    total_s += w[0];
                    total_m += w[1];
                }
                let zero = self.b.ins().iconst(I64, 0);
                let s_ptr = if total_s > 0 {
                    let slot = self.b.create_sized_stack_slot(StackSlotData::new(
                        StackSlotKind::ExplicitSlot,
                        (total_s * 8) as u32,
                        3,
                    ));
                    let base = self.b.ins().stack_addr(I64, slot, 0);
                    let mut off = 0usize;
                    for &cap in captures {
                        let ty = self.f.locals[cap];
                        let w = ty.width(self.layouts);
                        if w[0] > 0 {
                            let dst_p = self.b.ins().iadd_imm_s(base, (off * 8) as i64);
                            if ty.aggregate().is_some() {
                                let src_p = self.addr(cap, 0, 0);
                                self.words(dst_p, Some(src_p), w[0]);
                            } else {
                                let v = self.load(cap);
                                let word = match ty {
                                    Type::Float => {
                                        self.b.ins().bitcast(I64, MemFlagsData::new(), v)
                                    }
                                    Type::Bool => self.b.ins().uextend(I64, v),
                                    _ => v,
                                };
                                self.b.ins().store(MemFlagsData::trusted(), word, dst_p, 0);
                            }
                            off += w[0];
                        }
                    }
                    base
                } else {
                    zero
                };
                let m_ptr = if total_m > 0 {
                    let slot = self.b.create_sized_stack_slot(StackSlotData::new(
                        StackSlotKind::ExplicitSlot,
                        (total_m * 8) as u32,
                        3,
                    ));
                    let base = self.b.ins().stack_addr(I64, slot, 0);
                    let mut off = 0usize;
                    for &cap in captures {
                        let ty = self.f.locals[cap];
                        let w = ty.width(self.layouts);
                        if w[1] > 0 {
                            let dst_p = self.b.ins().iadd_imm_s(base, (off * 8) as i64);
                            if ty.aggregate().is_some() {
                                let src_p = self.addr(cap, 1, 0);
                                self.words(dst_p, Some(src_p), w[1]);
                            } else {
                                let v = self.load(cap);
                                self.b.ins().store(MemFlagsData::trusted(), v, dst_p, 0);
                            }
                            off += w[1];
                        }
                    }
                    base
                } else {
                    zero
                };
                let m_slot = i64::from((self.placement.offset(dest, 1) - 16) / 8);
                let idx = self.b.ins().iconst(I64, m_slot);
                let sw = self.b.ins().iconst(I64, total_s as i64);
                let mw = self.b.ins().iconst(I64, total_m as i64);
                let pos = self.b.ins().iconst(I64, inst.span.start as i64);
                let status = self.call(
                    self.ids.closure_env,
                    &[self.context, self.base, idx, s_ptr, sw, m_ptr, mw, pos],
                );
                self.propagate(status);
                return Ok(());
            }
            Op::ClosureLoad {
                env,
                scalar_off,
                managed_off,
            } => {
                let env_ptr = self.load(*env);
                let ty = self.f.locals[dest];
                let w = ty.width(self.layouts);
                let zero = self.b.ins().iconst(I64, 0);
                let s_dst = if w[0] > 0 {
                    if ty.aggregate().is_some() {
                        self.addr(dest, 0, 0)
                    } else {
                        let off = self.offset(dest);
                        self.b.ins().stack_addr(I64, self.frame, off)
                    }
                } else {
                    zero
                };
                let m_dst = if w[1] > 0 {
                    if ty.aggregate().is_some() {
                        self.addr(dest, 1, 0)
                    } else {
                        let off = self.offset(dest);
                        self.b.ins().stack_addr(I64, self.frame, off)
                    }
                } else {
                    zero
                };
                let so = self.b.ins().iconst(I64, *scalar_off as i64);
                let sw = self.b.ins().iconst(I64, w[0] as i64);
                let mo = self.b.ins().iconst(I64, *managed_off as i64);
                let mw = self.b.ins().iconst(I64, w[1] as i64);
                let _ = self.call(
                    self.ids.closure_load,
                    &[env_ptr, s_dst, so, sw, m_dst, mo, mw],
                );
                return Ok(());
            }
            Op::Call(target, args) => {
                let mut values = vec![self.context];
                for &arg in args {
                    if self.f.locals[arg].aggregate().is_some() {
                        self.range_args(arg, false, &mut values);
                    } else if self.f.locals[arg] != Type::Unit {
                        values.push(self.load(arg));
                    }
                }
                match self.f.locals[dest] {
                    Type::Struct(_)
                    | Type::Enum(_)
                    | Type::Tuple(_)
                    | Type::Option(_)
                    | Type::Result(_)
                    | Type::Fn(_) => self.range_args(dest, true, &mut values),
                    Type::Unit => values.push(self.b.ins().iconst(I64, 0)),
                    _ => {
                        let offset = self.offset(dest);
                        let zero = self.b.ins().iconst(I64, 0);
                        self.b.ins().stack_store(I64, zero, self.frame, offset);
                        values.push(self.b.ins().stack_addr(I64, self.frame, offset));
                    }
                }
                let status = self.call(self.ids.functions[*target], &values);
                self.propagate(status);
                return Ok(());
            }
            Op::CallIndirect(callee, args) => {
                let Type::Fn(sig_idx) = self.f.locals[*callee] else {
                    return Err("invalid CallIndirect callee".into());
                };
                let layout = &self.layouts[sig_idx];
                let ret_ty = layout.fields[0].ty;
                let mut sig = self.module.make_signature();
                sig.params.push(AbiParam::new(I64)); // context
                sig.params.push(AbiParam::new(I64)); // env_ptr
                for field in &layout.fields[1..] {
                    for &part in parts(field.ty) {
                        sig.params.push(AbiParam::new(part));
                    }
                }
                sig.params.push(AbiParam::new(I64)); // result address
                if ret_ty.aggregate().is_some() {
                    sig.params.push(AbiParam::new(I64));
                }
                sig.returns.push(AbiParam::new(I32));
                let sig_ref = self.b.import_signature(sig);

                let code_addr_ptr = self.addr(*callee, 0, 0);
                let env_addr_ptr = self.addr(*callee, 1, 0);
                let callee_addr = self
                    .b
                    .ins()
                    .load(I64, MemFlagsData::trusted(), code_addr_ptr, 0);
                let env_ptr = self
                    .b
                    .ins()
                    .load(I64, MemFlagsData::trusted(), env_addr_ptr, 0);

                let mut values = vec![self.context, env_ptr];
                for &arg in args {
                    if self.f.locals[arg].aggregate().is_some() {
                        self.range_args(arg, false, &mut values);
                    } else if self.f.locals[arg] != Type::Unit {
                        values.push(self.load(arg));
                    }
                }
                match self.f.locals[dest] {
                    Type::Struct(_)
                    | Type::Enum(_)
                    | Type::Tuple(_)
                    | Type::Option(_)
                    | Type::Result(_)
                    | Type::Fn(_) => self.range_args(dest, true, &mut values),
                    Type::Unit => values.push(self.b.ins().iconst(I64, 0)),
                    _ => {
                        let offset = self.offset(dest);
                        let zero = self.b.ins().iconst(I64, 0);
                        self.b.ins().stack_store(I64, zero, self.frame, offset);
                        values.push(self.b.ins().stack_addr(I64, self.frame, offset));
                    }
                }
                let inst = self.b.ins().call_indirect(sig_ref, callee_addr, &values);
                let status = self.b.inst_results(inst)[0];
                self.propagate(status);
                return Ok(());
            }
            Op::Print(arg) => {
                let pos = self.b.ins().iconst(I64, at as i64);
                let status = match self.f.locals[*arg] {
                    Type::Str => {
                        let (ptr, len) = self.string(*arg);
                        self.call(self.ids.print, &[self.context, ptr, len, pos])
                    }
                    Type::Int => {
                        let val = self.load(*arg);
                        self.call(self.ids.print_int, &[self.context, val, pos])
                    }
                    Type::Float => {
                        let val = self.load(*arg);
                        let bits = self.b.ins().bitcast(I64, MemFlagsData::new(), val);
                        self.call(self.ids.print_float, &[self.context, bits, pos])
                    }
                    Type::Bool => {
                        let b = self.load(*arg);
                        let val = self.b.ins().uextend(I64, b);
                        self.call(self.ids.print_bool, &[self.context, val, pos])
                    }
                    _ => return Err("invalid print operand".into()),
                };
                self.propagate(status);
                return Ok(());
            }
            Op::Write(arg) => {
                let status = match self.f.locals[*arg] {
                    Type::Str => {
                        let (ptr, len) = self.string(*arg);
                        self.call(self.ids.write_bytes, &[ptr, len])
                    }
                    Type::Int => {
                        let val = self.load(*arg);
                        self.call(self.ids.write_int, &[val])
                    }
                    Type::Float => {
                        let val = self.load(*arg);
                        let bits = self.b.ins().bitcast(I64, MemFlagsData::new(), val);
                        self.call(self.ids.write_float, &[bits])
                    }
                    Type::Bool => {
                        let b = self.load(*arg);
                        let val = self.b.ins().uextend(I64, b);
                        self.call(self.ids.write_bool, &[val])
                    }
                    _ => return Err("invalid write operand".into()),
                };
                self.emit_io_unit_result(dest, status, "write failed", at)?;
                return Ok(());
            }
            Op::Flush => {
                let status = self.call(self.ids.flush, &[]);
                self.emit_io_unit_result(dest, status, "flush failed", at)?;
                return Ok(());
            }
            Op::ReadLine => {
                let scratch = self.b.create_sized_stack_slot(StackSlotData::new(
                    StackSlotKind::ExplicitSlot,
                    16,
                    3,
                ));
                let buf_addr = self.b.ins().stack_addr(I64, scratch, 0);
                let len_addr = self.b.ins().stack_addr(I64, scratch, 8);
                let status = self.call(self.ids.read_line, &[buf_addr, len_addr]);

                let tag_off = self.placement.offset(dest, 0);
                let msg_off = self.placement.offset(dest, 1);

                let some_block = self.b.create_block();
                let check_eof = self.b.create_block();
                let eof_block = self.b.create_block();
                let err_block = self.b.create_block();
                let err_read = self.b.create_block();
                let check_utf8 = self.b.create_block();
                let err_utf8 = self.b.create_block();
                let err_long = self.b.create_block();
                let done_block = self.b.create_block();

                let is_some = self.b.ins().icmp_imm_s(IntCC::Equal, status, 0);
                self.b.ins().brif(is_some, some_block, &[], check_eof, &[]);

                // Ok(Some(line))
                self.b.switch_to_block(some_block);
                let len = self.b.ins().stack_load(I64, I64, scratch, 8);
                let out = self.allocate_managed_slot(dest, 0, len, at);
                let buf = self.b.ins().stack_load(I64, I64, scratch, 0);
                let len = self.b.ins().stack_load(I64, I64, scratch, 8);
                self.call(self.ids.copy_free, &[out, buf, len]);
                let zero = self.b.ins().iconst(I64, 0);
                let one = self.b.ins().iconst(I64, 1);
                self.b.ins().stack_store(I64, zero, self.frame, tag_off);
                self.b.ins().stack_store(I64, one, self.frame, tag_off + 8);
                self.b.ins().jump(done_block, &[]);

                // Ok(None) on clean EOF
                self.b.switch_to_block(check_eof);
                let is_eof = self.b.ins().icmp_imm_s(IntCC::Equal, status, 1);
                self.b.ins().brif(is_eof, eof_block, &[], err_block, &[]);

                self.b.switch_to_block(eof_block);
                let zero = self.b.ins().iconst(I64, 0);
                self.b.ins().stack_store(I64, zero, self.frame, tag_off);
                self.b.ins().stack_store(I64, zero, self.frame, tag_off + 8);
                self.b.ins().stack_store(I64, zero, self.frame, msg_off);
                self.b.ins().jump(done_block, &[]);

                // Err(IoError)
                self.b.switch_to_block(err_block);
                let one = self.b.ins().iconst(I64, 1);
                let code = self.b.ins().sextend(I64, status);
                self.b.ins().stack_store(I64, one, self.frame, tag_off);
                self.b.ins().stack_store(I64, code, self.frame, tag_off + 8);
                let is_read = self.b.ins().icmp_imm_s(IntCC::Equal, status, 3);
                self.b.ins().brif(is_read, err_read, &[], check_utf8, &[]);

                self.b.switch_to_block(err_read);
                self.emit_static_str_into_slot(dest, 0, "read failed", at)?;
                self.b.ins().jump(done_block, &[]);

                self.b.switch_to_block(check_utf8);
                let is_utf8 = self.b.ins().icmp_imm_s(IntCC::Equal, status, 4);
                self.b.ins().brif(is_utf8, err_utf8, &[], err_long, &[]);

                self.b.switch_to_block(err_utf8);
                self.emit_static_str_into_slot(dest, 0, "invalid UTF-8", at)?;
                self.b.ins().jump(done_block, &[]);

                self.b.switch_to_block(err_long);
                self.emit_static_str_into_slot(dest, 0, "line exceeds maximum length", at)?;
                self.b.ins().jump(done_block, &[]);

                self.b.switch_to_block(done_block);
                return Ok(());
            }
            Op::Input(prompt) => {
                if let Some(p) = prompt {
                    let (ptr, len) = self.string(*p);
                    let ws = self.call(self.ids.write_bytes, &[ptr, len]);
                    let wfail = self.b.ins().icmp_imm_s(IntCC::NotEqual, ws, 0);
                    let fail_w = self.b.create_block();
                    let ok_w = self.b.create_block();
                    self.b.ins().brif(wfail, fail_w, &[], ok_w, &[]);

                    self.b.switch_to_block(fail_w);
                    let kind = self.b.ins().iconst(I64, 3);
                    let pos = self.b.ins().iconst(I64, at as i64);
                    let code = self.call(self.ids.fail, &[self.context, kind, pos]);
                    if self.has_roots {
                        let cleanup = self.call(self.ids.leave, &[self.context, self.base]);
                        self.frame_status(cleanup, None);
                    }
                    self.b.ins().return_(&[code]);

                    self.b.switch_to_block(ok_w);
                    let fs = self.call(self.ids.flush, &[]);
                    let ffail = self.b.ins().icmp_imm_s(IntCC::NotEqual, fs, 0);
                    let fail_f = self.b.create_block();
                    let ok_f = self.b.create_block();
                    self.b.ins().brif(ffail, fail_f, &[], ok_f, &[]);

                    self.b.switch_to_block(fail_f);
                    let kind = self.b.ins().iconst(I64, 3);
                    let pos = self.b.ins().iconst(I64, at as i64);
                    let code = self.call(self.ids.fail, &[self.context, kind, pos]);
                    if self.has_roots {
                        let cleanup = self.call(self.ids.leave, &[self.context, self.base]);
                        self.frame_status(cleanup, None);
                    }
                    self.b.ins().return_(&[code]);

                    self.b.switch_to_block(ok_f);
                }

                let scratch = self.b.create_sized_stack_slot(StackSlotData::new(
                    StackSlotKind::ExplicitSlot,
                    16,
                    3,
                ));
                let buf_addr = self.b.ins().stack_addr(I64, scratch, 0);
                let len_addr = self.b.ins().stack_addr(I64, scratch, 8);
                let status = self.call(self.ids.read_line, &[buf_addr, len_addr]);

                let ok_block = self.b.create_block();
                let err_block = self.b.create_block();
                let is_ok = self.b.ins().icmp_imm_s(IntCC::Equal, status, 0);
                self.b.ins().brif(is_ok, ok_block, &[], err_block, &[]);

                self.b.switch_to_block(err_block);
                // Map read_line status 1(EOF)->6, 3(read)->7, 4(utf8)->8, 5(long)->9
                let is_eof = self.b.ins().icmp_imm_s(IntCC::Equal, status, 1);
                let six = self.b.ins().iconst(I64, 6);
                let ext = self.b.ins().sextend(I64, status);
                let shifted = self.b.ins().iadd_imm_s(ext, 4);
                let kind = self.b.ins().select(is_eof, six, shifted);
                let pos = self.b.ins().iconst(I64, at as i64);
                let code = self.call(self.ids.fail, &[self.context, kind, pos]);
                if self.has_roots {
                    let cleanup = self.call(self.ids.leave, &[self.context, self.base]);
                    self.frame_status(cleanup, None);
                }
                self.b.ins().return_(&[code]);

                self.b.switch_to_block(ok_block);
                let len = self.b.ins().stack_load(I64, I64, scratch, 8);
                let out = self.allocate(dest, len, at);
                let buf = self.b.ins().stack_load(I64, I64, scratch, 0);
                let len = self.b.ins().stack_load(I64, I64, scratch, 8);
                self.call(self.ids.copy_free, &[out, buf, len]);
                return Ok(());
            }
            Op::ToInt(arg) => {
                let scratch = self.b.create_sized_stack_slot(StackSlotData::new(
                    StackSlotKind::ExplicitSlot,
                    16,
                    3,
                ));
                let val_addr = self.b.ins().stack_addr(I64, scratch, 0);
                if self.f.locals[*arg] == Type::Float {
                    let val = self.load(*arg);
                    let bits = self.b.ins().bitcast(I64, MemFlagsData::new(), val);
                    let status = self.call(self.ids.float_to_int, &[bits, val_addr]);
                    let ok_block = self.b.create_block();
                    let err_block = self.b.create_block();
                    let is_ok = self.b.ins().icmp_imm_s(IntCC::Equal, status, 0);
                    self.b.ins().brif(is_ok, ok_block, &[], err_block, &[]);

                    self.b.switch_to_block(err_block);
                    // Map float_to_int status 1(NaN)->15, 2(inf)->16, 3(range)->17
                    let ext = self.b.ins().sextend(I64, status);
                    let kind = self.b.ins().iadd_imm_s(ext, 14);
                    let pos = self.b.ins().iconst(I64, at as i64);
                    let code = self.call(self.ids.fail, &[self.context, kind, pos]);
                    if self.has_roots {
                        let cleanup = self.call(self.ids.leave, &[self.context, self.base]);
                        self.frame_status(cleanup, None);
                    }
                    self.b.ins().return_(&[code]);

                    self.b.switch_to_block(ok_block);
                    self.b.ins().stack_load(I64, I64, scratch, 0)
                } else {
                    let (ptr, len) = self.string(*arg);
                    let pos_addr = self.b.ins().stack_addr(I64, scratch, 8);
                    let status = self.call(self.ids.parse_int, &[ptr, len, val_addr, pos_addr]);
                    let ok_block = self.b.create_block();
                    let err_block = self.b.create_block();
                    let is_ok = self.b.ins().icmp_imm_s(IntCC::Equal, status, 0);
                    self.b.ins().brif(is_ok, ok_block, &[], err_block, &[]);

                    self.b.switch_to_block(err_block);
                    // Map parse_int status 1->10, 2->11, 3->12
                    let ext = self.b.ins().sextend(I64, status);
                    let kind = self.b.ins().iadd_imm_s(ext, 9);
                    let pos = self.b.ins().iconst(I64, at as i64);
                    let code = self.call(self.ids.fail, &[self.context, kind, pos]);
                    if self.has_roots {
                        let cleanup = self.call(self.ids.leave, &[self.context, self.base]);
                        self.frame_status(cleanup, None);
                    }
                    self.b.ins().return_(&[code]);

                    self.b.switch_to_block(ok_block);
                    self.b.ins().stack_load(I64, I64, scratch, 0)
                }
            }
            Op::IntToFloat(arg) => {
                let val = self.load(*arg);
                self.b.ins().fcvt_from_sint(F64, val)
            }
            Op::ToFloat(arg) => {
                let (ptr, len) = self.string(*arg);
                let scratch = self.b.create_sized_stack_slot(StackSlotData::new(
                    StackSlotKind::ExplicitSlot,
                    16,
                    3,
                ));
                let bits_addr = self.b.ins().stack_addr(I64, scratch, 0);
                let pos_addr = self.b.ins().stack_addr(I64, scratch, 8);
                let status = self.call(self.ids.parse_float, &[ptr, len, bits_addr, pos_addr]);
                let ok_block = self.b.create_block();
                let err_block = self.b.create_block();
                let is_ok = self.b.ins().icmp_imm_s(IntCC::Equal, status, 0);
                self.b.ins().brif(is_ok, ok_block, &[], err_block, &[]);

                self.b.switch_to_block(err_block);
                // Map parse_float status 1(empty)->10, 2(char)->13, 3(overflow)->14
                let is_empty = self.b.ins().icmp_imm_s(IntCC::Equal, status, 1);
                let ten = self.b.ins().iconst(I64, 10);
                let ext = self.b.ins().sextend(I64, status);
                let shifted = self.b.ins().iadd_imm_s(ext, 11);
                let kind = self.b.ins().select(is_empty, ten, shifted);
                let pos = self.b.ins().iconst(I64, at as i64);
                let code = self.call(self.ids.fail, &[self.context, kind, pos]);
                if self.has_roots {
                    let cleanup = self.call(self.ids.leave, &[self.context, self.base]);
                    self.frame_status(cleanup, None);
                }
                self.b.ins().return_(&[code]);

                self.b.switch_to_block(ok_block);
                self.b.ins().stack_load(I64, F64, scratch, 0)
            }
            Op::ParseFloat(arg) => {
                let (ptr, len) = self.string(*arg);
                let bits_addr = self.addr(dest, 0, 1);
                let pos_addr = self.addr(dest, 0, 2);
                let status = self.call(self.ids.parse_float, &[ptr, len, bits_addr, pos_addr]);
                let failed = self.b.ins().icmp_imm_s(IntCC::NotEqual, status, 0);
                let err_block = self.b.create_block();
                let ok_block = self.b.create_block();
                let done_block = self.b.create_block();
                self.b.ins().brif(failed, err_block, &[], ok_block, &[]);

                let tag_off = self.placement.offset(dest, 0);
                let msg_off = self.placement.offset(dest, 1);

                self.b.switch_to_block(ok_block);
                let zero = self.b.ins().iconst(I64, 0);
                self.b.ins().stack_store(I64, zero, self.frame, tag_off);
                self.b
                    .ins()
                    .stack_store(I64, zero, self.frame, tag_off + 16);
                self.b.ins().stack_store(I64, zero, self.frame, msg_off);
                self.b.ins().jump(done_block, &[]);

                self.b.switch_to_block(err_block);
                let one = self.b.ins().iconst(I64, 1);
                let code = self.b.ins().sextend(I64, status);
                self.b.ins().stack_store(I64, one, self.frame, tag_off);
                self.b.ins().stack_store(I64, code, self.frame, tag_off + 8);
                let is_empty = self.b.ins().icmp_imm_s(IntCC::Equal, status, 1);
                let empty_block = self.b.create_block();
                let check_char = self.b.create_block();
                let invalid_block = self.b.create_block();
                let overflow_block = self.b.create_block();
                self.b
                    .ins()
                    .brif(is_empty, empty_block, &[], check_char, &[]);

                self.b.switch_to_block(empty_block);
                self.emit_static_str_into_slot(dest, 0, "empty input", at)?;
                self.b.ins().jump(done_block, &[]);

                self.b.switch_to_block(check_char);
                let is_invalid = self.b.ins().icmp_imm_s(IntCC::Equal, status, 2);
                self.b
                    .ins()
                    .brif(is_invalid, invalid_block, &[], overflow_block, &[]);

                self.b.switch_to_block(invalid_block);
                self.emit_static_str_into_slot(dest, 0, "invalid float character", at)?;
                self.b.ins().jump(done_block, &[]);

                self.b.switch_to_block(overflow_block);
                self.emit_static_str_into_slot(dest, 0, "float overflow", at)?;
                self.b.ins().jump(done_block, &[]);

                self.b.switch_to_block(done_block);
                return Ok(());
            }
            Op::FloatToInt(arg) => {
                let val = self.load(*arg);
                let bits = self.b.ins().bitcast(I64, MemFlagsData::new(), val);
                let val_addr = self.addr(dest, 0, 1);
                let status = self.call(self.ids.float_to_int, &[bits, val_addr]);
                let failed = self.b.ins().icmp_imm_s(IntCC::NotEqual, status, 0);
                let err_block = self.b.create_block();
                let ok_block = self.b.create_block();
                let done_block = self.b.create_block();
                self.b.ins().brif(failed, err_block, &[], ok_block, &[]);

                let tag_off = self.placement.offset(dest, 0);
                let msg_off = self.placement.offset(dest, 1);

                self.b.switch_to_block(ok_block);
                let zero = self.b.ins().iconst(I64, 0);
                self.b.ins().stack_store(I64, zero, self.frame, tag_off);
                self.b
                    .ins()
                    .stack_store(I64, zero, self.frame, tag_off + 16);
                self.b.ins().stack_store(I64, zero, self.frame, msg_off);
                self.b.ins().jump(done_block, &[]);

                self.b.switch_to_block(err_block);
                let one = self.b.ins().iconst(I64, 1);
                let zero = self.b.ins().iconst(I64, 0);
                let is_nan = self.b.ins().icmp_imm_s(IntCC::Equal, status, 1);
                let two = self.b.ins().iconst(I64, 2);
                let three = self.b.ins().iconst(I64, 3);
                let code = self.b.ins().select(is_nan, two, three);
                self.b.ins().stack_store(I64, one, self.frame, tag_off);
                self.b.ins().stack_store(I64, code, self.frame, tag_off + 8);
                self.b
                    .ins()
                    .stack_store(I64, zero, self.frame, tag_off + 16);

                let nan_block = self.b.create_block();
                let check_inf = self.b.create_block();
                let inf_block = self.b.create_block();
                let range_block = self.b.create_block();
                self.b.ins().brif(is_nan, nan_block, &[], check_inf, &[]);

                self.b.switch_to_block(nan_block);
                self.emit_static_str_into_slot(dest, 0, "cannot convert NaN to int", at)?;
                self.b.ins().jump(done_block, &[]);

                self.b.switch_to_block(check_inf);
                let is_inf = self.b.ins().icmp_imm_s(IntCC::Equal, status, 2);
                self.b.ins().brif(is_inf, inf_block, &[], range_block, &[]);

                self.b.switch_to_block(inf_block);
                self.emit_static_str_into_slot(dest, 0, "cannot convert infinity to int", at)?;
                self.b.ins().jump(done_block, &[]);

                self.b.switch_to_block(range_block);
                self.emit_static_str_into_slot(dest, 0, "float out of int range", at)?;
                self.b.ins().jump(done_block, &[]);

                self.b.switch_to_block(done_block);
                return Ok(());
            }
            Op::ToStr(arg) => {
                match self.f.locals[*arg] {
                    Type::Int => {
                        let val = self.load(*arg);
                        let len32 = self.call(self.ids.int_str_len, &[val]);
                        let len = self.b.ins().sextend(I64, len32);
                        let out = self.allocate(dest, len, at);
                        let val = self.load(*arg);
                        self.call(self.ids.int_to_str, &[val, out]);
                    }
                    Type::Float => {
                        let val = self.load(*arg);
                        let bits = self.b.ins().bitcast(I64, MemFlagsData::new(), val);
                        let len32 = self.call(self.ids.float_str_len, &[bits]);
                        let len = self.b.ins().sextend(I64, len32);
                        let out = self.allocate(dest, len, at);
                        let val = self.load(*arg);
                        let bits = self.b.ins().bitcast(I64, MemFlagsData::new(), val);
                        self.call(self.ids.float_to_str, &[bits, out]);
                    }
                    Type::Bool => {
                        let b = self.load(*arg);
                        let true_block = self.b.create_block();
                        let false_block = self.b.create_block();
                        let done_block = self.b.create_block();
                        self.b.ins().brif(b, true_block, &[], false_block, &[]);

                        self.b.switch_to_block(true_block);
                        self.emit_static_str_into_slot(dest, 0, "true", at)?;
                        self.b.ins().jump(done_block, &[]);

                        self.b.switch_to_block(false_block);
                        self.emit_static_str_into_slot(dest, 0, "false", at)?;
                        self.b.ins().jump(done_block, &[]);

                        self.b.switch_to_block(done_block);
                    }
                    _ => return Err("invalid ToStr operand".into()),
                }
                return Ok(());
            }
            Op::ParseInt(arg) => {
                let (ptr, len) = self.string(*arg);
                let val_addr = self.addr(dest, 0, 1);
                let pos_addr = self.addr(dest, 0, 2);
                let status = self.call(self.ids.parse_int, &[ptr, len, val_addr, pos_addr]);
                let failed = self.b.ins().icmp_imm_s(IntCC::NotEqual, status, 0);
                let err_block = self.b.create_block();
                let ok_block = self.b.create_block();
                let done_block = self.b.create_block();
                self.b.ins().brif(failed, err_block, &[], ok_block, &[]);

                let tag_off = self.placement.offset(dest, 0);
                let msg_off = self.placement.offset(dest, 1);

                self.b.switch_to_block(ok_block);
                let zero = self.b.ins().iconst(I64, 0);
                self.b.ins().stack_store(I64, zero, self.frame, tag_off);
                self.b
                    .ins()
                    .stack_store(I64, zero, self.frame, tag_off + 16);
                self.b.ins().stack_store(I64, zero, self.frame, msg_off);
                self.b.ins().jump(done_block, &[]);

                self.b.switch_to_block(err_block);
                let one = self.b.ins().iconst(I64, 1);
                let code = self.b.ins().sextend(I64, status);
                self.b.ins().stack_store(I64, one, self.frame, tag_off);
                self.b.ins().stack_store(I64, code, self.frame, tag_off + 8);
                let is_empty = self.b.ins().icmp_imm_s(IntCC::Equal, status, 1);
                let empty_block = self.b.create_block();
                let check_char = self.b.create_block();
                let invalid_block = self.b.create_block();
                let overflow_block = self.b.create_block();
                self.b
                    .ins()
                    .brif(is_empty, empty_block, &[], check_char, &[]);

                self.b.switch_to_block(empty_block);
                self.emit_static_str_into_slot(dest, 0, "empty input", at)?;
                self.b.ins().jump(done_block, &[]);

                self.b.switch_to_block(check_char);
                let is_invalid = self.b.ins().icmp_imm_s(IntCC::Equal, status, 2);
                self.b
                    .ins()
                    .brif(is_invalid, invalid_block, &[], overflow_block, &[]);

                self.b.switch_to_block(invalid_block);
                self.emit_static_str_into_slot(dest, 0, "invalid integer character", at)?;
                self.b.ins().jump(done_block, &[]);

                self.b.switch_to_block(overflow_block);
                self.emit_static_str_into_slot(dest, 0, "integer overflow", at)?;
                self.b.ins().jump(done_block, &[]);

                self.b.switch_to_block(done_block);
                return Ok(());
            }
            Op::MathUnary(op, x) => {
                if *op == MathFn::Abs && self.f.locals[*x] == Type::Int {
                    let a = self.load(*x);
                    let min = self.b.ins().icmp_imm_s(IntCC::Equal, a, i64::MIN);
                    self.guard(min, Failure::Overflow(at));
                    let neg = self.b.ins().ineg(a);
                    let is_neg = self.b.ins().icmp_imm_s(IntCC::SignedLessThan, a, 0);
                    self.b.ins().select(is_neg, neg, a)
                } else {
                    let code = match op {
                        MathFn::Abs => 0,
                        MathFn::Sqrt => 1,
                        MathFn::Floor => 2,
                        MathFn::Ceil => 3,
                        MathFn::Round => 4,
                        MathFn::Sin => 5,
                        MathFn::Cos => 6,
                        MathFn::Tan => 7,
                        MathFn::Log => 8,
                        MathFn::Log10 => 9,
                        MathFn::Exp => 10,
                        _ => return Err("invalid unary math op".into()),
                    };
                    let val = self.load(*x);
                    let bits = self.b.ins().bitcast(I64, MemFlagsData::new(), val);
                    let op_val = self.b.ins().iconst(I64, code);
                    let res_bits = self.call(self.ids.math_unary, &[op_val, bits]);
                    self.b.ins().bitcast(F64, MemFlagsData::new(), res_bits)
                }
            }
            Op::MathBinary(op, x, y) => {
                if self.f.locals[*x] == Type::Int {
                    let a = self.load(*x);
                    let b = self.load(*y);
                    let cc = if *op == MathFn::Min {
                        IntCC::SignedLessThan
                    } else {
                        IntCC::SignedGreaterThan
                    };
                    let take_a = self.b.ins().icmp(cc, a, b);
                    self.b.ins().select(take_a, a, b)
                } else {
                    let code = match op {
                        MathFn::Pow => 0,
                        MathFn::Min => 1,
                        MathFn::Max => 2,
                        _ => return Err("invalid binary math op".into()),
                    };
                    let a = self.load(*x);
                    let b = self.load(*y);
                    let a_bits = self.b.ins().bitcast(I64, MemFlagsData::new(), a);
                    let b_bits = self.b.ins().bitcast(I64, MemFlagsData::new(), b);
                    let op_val = self.b.ins().iconst(I64, code);
                    let res_bits = self.call(self.ids.math_binary, &[op_val, a_bits, b_bits]);
                    self.b.ins().bitcast(F64, MemFlagsData::new(), res_bits)
                }
            }
            Op::ListNew | Op::ArrayNew(_) => {
                self.clear(&[dest]);
                let offset = self.offset(dest);
                let index = self.b.ins().iconst(I64, i64::from((offset - 16) / 8));
                let pos = self.b.ins().iconst(I64, at as i64);
                let status = self.call(self.ids.list_new, &[self.context, self.base, index, pos]);
                self.propagate(status);
                if let Op::ArrayNew(values) = &inst.op {
                    for &val in values {
                        let hdr = self.load(dest);
                        let (sw, mw, s_addr, m_addr) = self.elem_src_addrs(val);
                        let status = self.call(
                            self.ids.list_push,
                            &[self.context, hdr, sw, mw, s_addr, m_addr, pos],
                        );
                        self.propagate(status);
                    }
                }
                return Ok(());
            }
            Op::ListLen(list) => {
                let hdr = self.load(*list);
                self.call(self.ids.list_len, &[hdr])
            }
            Op::ListPush(list, val) => {
                let hdr = self.load(*list);
                let (sw, mw, s_addr, m_addr) = self.elem_src_addrs(*val);
                let pos = self.b.ins().iconst(I64, at as i64);
                let status = self.call(
                    self.ids.list_push,
                    &[self.context, hdr, sw, mw, s_addr, m_addr, pos],
                );
                self.propagate(status);
                return Ok(());
            }
            Op::ListGet(list, idx) => {
                let hdr = self.load(*list);
                let index = self.load(*idx);
                let (sw, mw, s_addr, m_addr, bool_slot) = self.elem_dst_addrs(dest, 0);
                let pos = self.b.ins().iconst(I64, at as i64);
                let status = self.call(
                    self.ids.list_get,
                    &[self.context, hdr, index, sw, mw, s_addr, m_addr, pos],
                );
                self.propagate(status);
                if let Some(slot) = bool_slot {
                    let v = self.b.ins().stack_load(I64, I64, slot, 0);
                    let b = self.b.ins().ireduce(I8, v);
                    self.store(dest, b);
                }
                return Ok(());
            }
            Op::ListGetOpt(list, idx) => {
                let hdr = self.load(*list);
                let index = self.load(*idx);
                let Type::Option(opt) = self.f.locals[dest] else {
                    return Err("invalid Option destination".into());
                };
                for (part, n) in self.layouts[opt].width.into_iter().enumerate() {
                    if n != 0 {
                        let a = self.addr(dest, part, 0);
                        self.words(a, None, n);
                    }
                }
                let (sw, mw, s_addr, m_addr, _) = self.elem_dst_addrs(dest, 1);
                let found = self.call(self.ids.list_get_opt, &[hdr, index, sw, mw, s_addr, m_addr]);
                let tag = self.b.ins().sextend(I64, found);
                self.store(dest, tag);
                return Ok(());
            }
            Op::ListSet(list, idx, val) => {
                let hdr = self.load(*list);
                let index = self.load(*idx);
                let (sw, mw, s_addr, m_addr) = self.elem_src_addrs(*val);
                let pos = self.b.ins().iconst(I64, at as i64);
                let status = self.call(
                    self.ids.list_set,
                    &[self.context, hdr, index, sw, mw, s_addr, m_addr, pos],
                );
                self.propagate(status);
                return Ok(());
            }
            Op::ListPop(list) => {
                let hdr = self.load(*list);
                let Type::Option(opt) = self.f.locals[dest] else {
                    return Err("invalid Option destination".into());
                };
                for (part, n) in self.layouts[opt].width.into_iter().enumerate() {
                    if n != 0 {
                        let a = self.addr(dest, part, 0);
                        self.words(a, None, n);
                    }
                }
                let (sw, mw, s_addr, m_addr, _) = self.elem_dst_addrs(dest, 1);
                let found = self.call(self.ids.list_pop, &[hdr, sw, mw, s_addr, m_addr]);
                let tag = self.b.ins().sextend(I64, found);
                self.store(dest, tag);
                return Ok(());
            }
            Op::ListInsert(list, idx, val) => {
                let hdr = self.load(*list);
                let index = self.load(*idx);
                let (sw, mw, s_addr, m_addr) = self.elem_src_addrs(*val);
                let pos = self.b.ins().iconst(I64, at as i64);
                let status = self.call(
                    self.ids.list_insert,
                    &[self.context, hdr, index, sw, mw, s_addr, m_addr, pos],
                );
                self.propagate(status);
                return Ok(());
            }
            Op::ListRemove(list, idx) => {
                let hdr = self.load(*list);
                let index = self.load(*idx);
                let (sw, mw, s_addr, m_addr, bool_slot) = self.elem_dst_addrs(dest, 0);
                let pos = self.b.ins().iconst(I64, at as i64);
                let status = self.call(
                    self.ids.list_remove,
                    &[self.context, hdr, index, sw, mw, s_addr, m_addr, pos],
                );
                self.propagate(status);
                if let Some(slot) = bool_slot {
                    let v = self.b.ins().stack_load(I64, I64, slot, 0);
                    let b = self.b.ins().ireduce(I8, v);
                    self.store(dest, b);
                }
                return Ok(());
            }
            Op::ListClear(list) => {
                let hdr = self.load(*list);
                let Type::List(i) = self.f.locals[*list] else {
                    return Err("invalid List operand".into());
                };
                let mw = self.layouts[i].fields[0].ty.width(self.layouts)[1];
                let mw_v = self.b.ins().iconst(I64, mw as i64);
                self.call(self.ids.list_clear, &[hdr, mw_v]);
                return Ok(());
            }
            Op::ListContains(list, val) => {
                let hdr = self.load(*list);
                let (kind, needle) = match self.f.locals[*val] {
                    Type::Int => (0, self.load(*val)),
                    Type::Bool => {
                        let b = self.load(*val);
                        (0, self.b.ins().uextend(I64, b))
                    }
                    Type::Float => {
                        let f = self.load(*val);
                        (1, self.b.ins().bitcast(I64, MemFlagsData::new(), f))
                    }
                    Type::Str => (2, self.load(*val)),
                    _ => return Err("unsupported ListContains element type".into()),
                };
                let kind_v = self.b.ins().iconst(I64, kind);
                let found = self.call(self.ids.list_contains, &[hdr, kind_v, needle]);
                self.b.ins().icmp_imm_s(IntCC::NotEqual, found, 0)
            }
            Op::ListJoin(list, sep) => {
                self.clear(&[dest]);
                let offset = self.offset(dest);
                let index = self.b.ins().iconst(I64, i64::from((offset - 16) / 8));
                let lhdr = self.load(*list);
                let shdr = self.load(*sep);
                let pos = self.b.ins().iconst(I64, at as i64);
                let status = self.call(
                    self.ids.list_join,
                    &[self.context, self.base, index, lhdr, shdr, pos],
                );
                self.propagate(status);
                return Ok(());
            }
            Op::MapNew => {
                self.clear(&[dest]);
                let offset = self.offset(dest);
                let index = self.b.ins().iconst(I64, i64::from((offset - 16) / 8));
                let pos = self.b.ins().iconst(I64, at as i64);
                let status = self.call(self.ids.map_new, &[self.context, self.base, index, pos]);
                self.propagate(status);
                return Ok(());
            }
            Op::MapLen(m) => {
                let hdr = self.load(*m);
                self.call(self.ids.map_len, &[hdr])
            }
            Op::MapClear(m) => {
                let hdr = self.load(*m);
                let v_mw = match self.f.locals[*m] {
                    Type::Map(i) => self.layouts[i].fields[1].ty.width(self.layouts)[1],
                    _ => 0,
                };
                let key_is_str = match self.f.locals[*m] {
                    Type::Map(i) | Type::Set(i) => {
                        i64::from(self.layouts[i].fields[0].ty == Type::Str)
                    }
                    _ => 0,
                };
                let kis = self.b.ins().iconst(I64, key_is_str);
                let mw = self.b.ins().iconst(I64, v_mw as i64);
                let _ = self.call(self.ids.map_clear, &[hdr, kis, mw]);
                return Ok(());
            }
            Op::MapContains(m, k) => {
                let hdr = self.load(*m);
                let key_is_str = match self.f.locals[*m] {
                    Type::Map(i) | Type::Set(i) => {
                        i64::from(self.layouts[i].fields[0].ty == Type::Str)
                    }
                    _ => 0,
                };
                let kis = self.b.ins().iconst(I64, key_is_str);
                let raw_k = self.load(*k);
                let kval = if self.f.locals[*k] == Type::Bool {
                    self.b.ins().uextend(I64, raw_k)
                } else {
                    raw_k
                };
                let r = self.call(self.ids.map_contains, &[hdr, kis, kval]);
                self.b.ins().icmp_imm_s(IntCC::NotEqual, r, 0)
            }
            Op::MapInsert(m, k, v_opt) => {
                let hdr = self.load(*m);
                let key_is_str = match self.f.locals[*m] {
                    Type::Map(i) | Type::Set(i) => {
                        i64::from(self.layouts[i].fields[0].ty == Type::Str)
                    }
                    _ => 0,
                };
                let kis = self.b.ins().iconst(I64, key_is_str);
                let raw_k = self.load(*k);
                let kval = if self.f.locals[*k] == Type::Bool {
                    self.b.ins().uextend(I64, raw_k)
                } else {
                    raw_k
                };
                let (sw, mw, s_addr, m_addr) = if let Some(v) = v_opt {
                    self.elem_src_addrs(*v)
                } else {
                    let z = self.b.ins().iconst(I64, 0);
                    (z, z, z, z)
                };
                let scratch = self.b.create_sized_stack_slot(StackSlotData::new(
                    StackSlotKind::ExplicitSlot,
                    8,
                    3,
                ));
                let inserted_out = self.b.ins().stack_addr(I64, scratch, 0);
                let pos = self.b.ins().iconst(I64, at as i64);
                let status = self.call(
                    self.ids.map_insert,
                    &[
                        self.context,
                        hdr,
                        kis,
                        kval,
                        sw,
                        mw,
                        s_addr,
                        m_addr,
                        inserted_out,
                        pos,
                    ],
                );
                self.propagate(status);
                if v_opt.is_none() {
                    let ins = self.b.ins().stack_load(I64, I64, scratch, 0);
                    let b = self.b.ins().icmp_imm_s(IntCC::NotEqual, ins, 0);
                    self.store(dest, b);
                }
                return Ok(());
            }
            Op::MapGet(m, k) => {
                let hdr = self.load(*m);
                let Type::Option(opt) = self.f.locals[dest] else {
                    return Err("invalid Option destination".into());
                };
                for (part, n) in self.layouts[opt].width.into_iter().enumerate() {
                    if n != 0 {
                        let a = self.addr(dest, part, 0);
                        self.words(a, None, n);
                    }
                }
                let key_is_str = match self.f.locals[*m] {
                    Type::Map(i) => i64::from(self.layouts[i].fields[0].ty == Type::Str),
                    _ => 0,
                };
                let kis = self.b.ins().iconst(I64, key_is_str);
                let raw_k = self.load(*k);
                let kval = if self.f.locals[*k] == Type::Bool {
                    self.b.ins().uextend(I64, raw_k)
                } else {
                    raw_k
                };
                let (sw, mw, s_addr, m_addr, _) = self.elem_dst_addrs(dest, 1);
                let found = self.call(self.ids.map_get, &[hdr, kis, kval, sw, mw, s_addr, m_addr]);
                let tag = self.b.ins().sextend(I64, found);
                self.store(dest, tag);
                return Ok(());
            }
            Op::MapRemove(m, k) => {
                let hdr = self.load(*m);
                let key_is_str = match self.f.locals[*m] {
                    Type::Map(i) | Type::Set(i) => {
                        i64::from(self.layouts[i].fields[0].ty == Type::Str)
                    }
                    _ => 0,
                };
                let kis = self.b.ins().iconst(I64, key_is_str);
                let raw_k = self.load(*k);
                let kval = if self.f.locals[*k] == Type::Bool {
                    self.b.ins().uextend(I64, raw_k)
                } else {
                    raw_k
                };
                if let Type::Option(opt) = self.f.locals[dest] {
                    for (part, n) in self.layouts[opt].width.into_iter().enumerate() {
                        if n != 0 {
                            let a = self.addr(dest, part, 0);
                            self.words(a, None, n);
                        }
                    }
                    let (sw, mw, s_addr, m_addr, _) = self.elem_dst_addrs(dest, 1);
                    let found = self.call(
                        self.ids.map_remove,
                        &[hdr, kis, kval, sw, mw, s_addr, m_addr],
                    );
                    let tag = self.b.ins().sextend(I64, found);
                    self.store(dest, tag);
                    return Ok(());
                } else {
                    let z = self.b.ins().iconst(I64, 0);
                    let found = self.call(self.ids.map_remove, &[hdr, kis, kval, z, z, z, z]);
                    let b = self.b.ins().icmp_imm_s(IntCC::NotEqual, found, 0);
                    self.store(dest, b);
                    return Ok(());
                }
            }
            Op::MapKeys(m) => {
                self.clear(&[dest]);
                let offset = self.offset(dest);
                let index = self.b.ins().iconst(I64, i64::from((offset - 16) / 8));
                let hdr = self.load(*m);
                let key_is_str = match self.f.locals[*m] {
                    Type::Map(i) | Type::Set(i) => {
                        i64::from(self.layouts[i].fields[0].ty == Type::Str)
                    }
                    _ => 0,
                };
                let kis = self.b.ins().iconst(I64, key_is_str);
                let pos = self.b.ins().iconst(I64, at as i64);
                let status = self.call(
                    self.ids.map_keys,
                    &[self.context, self.base, index, hdr, kis, pos],
                );
                self.propagate(status);
                return Ok(());
            }
            Op::StrLen(s) => {
                let (ptr, len) = self.string(*s);
                self.call(self.ids.str_len, &[ptr, len])
            }
            Op::StrByteLen(s) => {
                let (_, len) = self.string(*s);
                len
            }
            Op::StrContains(a, b) => {
                let (ap, al) = self.string(*a);
                let (bp, bl) = self.string(*b);
                let r = self.call(self.ids.str_contains, &[ap, al, bp, bl]);
                self.b.ins().icmp_imm_s(IntCC::NotEqual, r, 0)
            }
            Op::StrStartsWith(a, b) => {
                let (ap, al) = self.string(*a);
                let (bp, bl) = self.string(*b);
                let r = self.call(self.ids.str_starts_with, &[ap, al, bp, bl]);
                self.b.ins().icmp_imm_s(IntCC::NotEqual, r, 0)
            }
            Op::StrEndsWith(a, b) => {
                let (ap, al) = self.string(*a);
                let (bp, bl) = self.string(*b);
                let r = self.call(self.ids.str_ends_with, &[ap, al, bp, bl]);
                self.b.ins().icmp_imm_s(IntCC::NotEqual, r, 0)
            }
            Op::StrTrim(s) | Op::StrTrimStart(s) | Op::StrTrimEnd(s) => {
                self.clear(&[dest]);
                let offset = self.offset(dest);
                let index = self.b.ins().iconst(I64, i64::from((offset - 16) / 8));
                let shdr = self.load(*s);
                let mode = self.b.ins().iconst(
                    I64,
                    match inst.op {
                        Op::StrTrim(_) => 0,
                        Op::StrTrimStart(_) => 1,
                        _ => 2,
                    },
                );
                let pos = self.b.ins().iconst(I64, at as i64);
                let status = self.call(
                    self.ids.str_trim,
                    &[self.context, self.base, index, shdr, mode, pos],
                );
                self.propagate(status);
                return Ok(());
            }
            Op::StrRepeat(s, n) => {
                self.clear(&[dest]);
                let offset = self.offset(dest);
                let index = self.b.ins().iconst(I64, i64::from((offset - 16) / 8));
                let shdr = self.load(*s);
                let count = self.load(*n);
                let pos = self.b.ins().iconst(I64, at as i64);
                let status = self.call(
                    self.ids.str_repeat,
                    &[self.context, self.base, index, shdr, count, pos],
                );
                self.propagate(status);
                return Ok(());
            }
            Op::StrFind(s, needle) => {
                let (ap, al) = self.string(*s);
                let (bp, bl) = self.string(*needle);
                let out_addr = self.addr(dest, 0, 0);
                let _ = self.call(self.ids.str_find, &[ap, al, bp, bl, out_addr]);
                return Ok(());
            }
            Op::StrSubstring(s, start, end) => {
                self.clear(&[dest]);
                let offset = self.offset(dest);
                let index = self.b.ins().iconst(I64, i64::from((offset - 16) / 8));
                let shdr = self.load(*s);
                let a = self.load(*start);
                let b = self.load(*end);
                let pos = self.b.ins().iconst(I64, at as i64);
                let status = self.call(
                    self.ids.str_substring,
                    &[self.context, self.base, index, shdr, a, b, pos],
                );
                self.propagate(status);
                return Ok(());
            }
            Op::StrToUpper(s) | Op::StrToLower(s) => {
                self.clear(&[dest]);
                let offset = self.offset(dest);
                let index = self.b.ins().iconst(I64, i64::from((offset - 16) / 8));
                let shdr = self.load(*s);
                let upper = self
                    .b
                    .ins()
                    .iconst(I64, i64::from(matches!(inst.op, Op::StrToUpper(_))));
                let pos = self.b.ins().iconst(I64, at as i64);
                let status = self.call(
                    self.ids.str_case,
                    &[self.context, self.base, index, shdr, upper, pos],
                );
                self.propagate(status);
                return Ok(());
            }
            Op::StrSplit(s, sep) => {
                self.clear(&[dest]);
                let offset = self.offset(dest);
                let index = self.b.ins().iconst(I64, i64::from((offset - 16) / 8));
                let shdr = self.load(*s);
                let dhdr = self.load(*sep);
                let pos = self.b.ins().iconst(I64, at as i64);
                let status = self.call(
                    self.ids.str_split,
                    &[self.context, self.base, index, shdr, dhdr, pos],
                );
                self.propagate(status);
                return Ok(());
            }
            Op::StrReplace(s, from, to) => {
                self.clear(&[dest]);
                let offset = self.offset(dest);
                let index = self.b.ins().iconst(I64, i64::from((offset - 16) / 8));
                let shdr = self.load(*s);
                let fhdr = self.load(*from);
                let thdr = self.load(*to);
                let pos = self.b.ins().iconst(I64, at as i64);
                let status = self.call(
                    self.ids.str_replace,
                    &[self.context, self.base, index, shdr, fhdr, thdr, pos],
                );
                self.propagate(status);
                return Ok(());
            }
            Op::StdCall(op, args) => {
                let pos = self.b.ins().iconst(I64, at as i64);
                match op {
                    StdFn::Sha256 | StdFn::HmacSha256 => {
                        let slot = i64::from((self.offset(dest) - 16) / 8);
                        let index = self.b.ins().iconst(I64, slot);
                        let data = self.load(*args.last().unwrap());
                        let key = if args.len() == 2 {
                            self.load(args[0])
                        } else {
                            self.b.ins().iconst(I64, 0)
                        };
                        let status = self.call(
                            self.ids.digest,
                            &[self.context, self.base, index, data, key],
                        );
                        self.propagate(status);
                        return Ok(());
                    }
                    StdFn::SecureEq => {
                        let a = self.load(args[0]);
                        let b = self.load(args[1]);
                        let r = self.call(self.ids.secure_eq, &[a, b]);
                        let equal = self.b.ins().icmp_imm_s(IntCC::NotEqual, r, 0);
                        self.store(dest, equal);
                        return Ok(());
                    }
                    StdFn::RegexMatch
                    | StdFn::TimeParse
                    | StdFn::TimeFormat
                    | StdFn::FileSize
                    | StdFn::FileModified
                    | StdFn::FileSymlink
                    | StdFn::TempFile => {
                        self.clear(&[dest]);
                        let scalar = self.addr(dest, 0, 0);
                        let zero = self.b.ins().iconst(I64, 0);
                        self.b.ins().store(MemFlagsData::trusted(), zero, scalar, 0);
                        self.b.ins().store(MemFlagsData::trusted(), zero, scalar, 8);
                        let slot = i64::from((self.placement.offset(dest, 1) - 16) / 8);
                        let index = self.b.ins().iconst(I64, slot);
                        let a = self.load(args[0]);
                        let b = if args.len() == 2 {
                            self.load(args[1])
                        } else {
                            zero
                        };
                        let kind = self.b.ins().iconst(
                            I64,
                            match op {
                                StdFn::RegexMatch => 0,
                                StdFn::TimeParse => 1,
                                StdFn::TimeFormat => 2,
                                StdFn::FileSize => 3,
                                StdFn::FileModified => 4,
                                StdFn::FileSymlink => 5,
                                StdFn::TempFile => 6,
                                _ => unreachable!(),
                            },
                        );
                        let status = self.call(
                            self.ids.standard,
                            &[self.context, self.base, index, scalar, kind, a, b],
                        );
                        self.propagate(status);
                        return Ok(());
                    }
                    StdFn::EnvArgs => {
                        self.clear(&[dest]);
                        let offset = self.offset(dest);
                        let index = self.b.ins().iconst(I64, i64::from((offset - 16) / 8));
                        let status =
                            self.call(self.ids.env_args, &[self.context, self.base, index, pos]);
                        self.propagate(status);
                        return Ok(());
                    }
                    StdFn::EnvGet => {
                        self.clear(&[dest]);
                        let tag_addr = self.addr(dest, 0, 0);
                        let zero = self.b.ins().iconst(I64, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, tag_addr, 0);
                        let slot = i64::from((self.placement.offset(dest, 1) - 16) / 8);
                        let index = self.b.ins().iconst(I64, slot);
                        let name_hdr = self.load(args[0]);
                        let status = self.call(
                            self.ids.env_get,
                            &[self.context, self.base, index, tag_addr, name_hdr, pos],
                        );
                        self.propagate(status);
                        return Ok(());
                    }
                    StdFn::EnvExit => {
                        let code = self.load(args[0]);
                        let _ = self.call(self.ids.env_exit, &[code]);
                        return Ok(());
                    }
                    StdFn::EnvSet => {
                        self.clear(&[dest]);
                        let scalar_addr = self.addr(dest, 0, 0);
                        let zero = self.b.ins().iconst(I64, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 8);
                        let slot = i64::from((self.placement.offset(dest, 1) - 16) / 8);
                        let index = self.b.ins().iconst(I64, slot);
                        let nhdr = self.load(args[0]);
                        let vhdr = self.load(args[1]);
                        let status = self.call(
                            self.ids.env_set,
                            &[self.context, self.base, index, scalar_addr, nhdr, vhdr, pos],
                        );
                        self.propagate(status);
                        return Ok(());
                    }
                    StdFn::EnvRemove => {
                        self.clear(&[dest]);
                        let scalar_addr = self.addr(dest, 0, 0);
                        let zero = self.b.ins().iconst(I64, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 8);
                        let slot = i64::from((self.placement.offset(dest, 1) - 16) / 8);
                        let index = self.b.ins().iconst(I64, slot);
                        let nhdr = self.load(args[0]);
                        let status = self.call(
                            self.ids.env_remove,
                            &[self.context, self.base, index, scalar_addr, nhdr, pos],
                        );
                        self.propagate(status);
                        return Ok(());
                    }
                    StdFn::EnvCurrentDir => {
                        self.clear(&[dest]);
                        let scalar_addr = self.addr(dest, 0, 0);
                        let zero = self.b.ins().iconst(I64, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 8);
                        let slot = i64::from((self.placement.offset(dest, 1) - 16) / 8);
                        let index = self.b.ins().iconst(I64, slot);
                        let status = self.call(
                            self.ids.env_current_dir,
                            &[self.context, self.base, index, scalar_addr, pos],
                        );
                        self.propagate(status);
                        return Ok(());
                    }
                    StdFn::EnvHomeDir => {
                        self.clear(&[dest]);
                        let tag_addr = self.addr(dest, 0, 0);
                        let zero = self.b.ins().iconst(I64, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, tag_addr, 0);
                        let slot = i64::from((self.placement.offset(dest, 1) - 16) / 8);
                        let index = self.b.ins().iconst(I64, slot);
                        let status = self.call(
                            self.ids.env_home_dir,
                            &[self.context, self.base, index, tag_addr, pos],
                        );
                        self.propagate(status);
                        return Ok(());
                    }
                    StdFn::PathJoin => {
                        self.clear(&[dest]);
                        let offset = self.offset(dest);
                        let index = self.b.ins().iconst(I64, i64::from((offset - 16) / 8));
                        let ahdr = self.load(args[0]);
                        let bhdr = self.load(args[1]);
                        let status = self.call(
                            self.ids.path_join,
                            &[self.context, self.base, index, ahdr, bhdr, pos],
                        );
                        self.propagate(status);
                        return Ok(());
                    }
                    StdFn::PathFileName
                    | StdFn::PathParent
                    | StdFn::PathFileStem
                    | StdFn::PathExtension => {
                        self.clear(&[dest]);
                        let tag_addr = self.addr(dest, 0, 0);
                        let zero = self.b.ins().iconst(I64, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, tag_addr, 0);
                        let slot = i64::from((self.placement.offset(dest, 1) - 16) / 8);
                        let index = self.b.ins().iconst(I64, slot);
                        let phdr = self.load(args[0]);
                        let kind = self.b.ins().iconst(
                            I64,
                            match op {
                                StdFn::PathFileName => 0,
                                StdFn::PathParent => 1,
                                StdFn::PathFileStem => 3,
                                _ => 2,
                            },
                        );
                        let status = self.call(
                            self.ids.path_part,
                            &[self.context, self.base, index, tag_addr, phdr, kind, pos],
                        );
                        self.propagate(status);
                        return Ok(());
                    }
                    StdFn::PathIsAbsolute => {
                        let phdr = self.load(args[0]);
                        let r = self.call(self.ids.path_is_abs, &[phdr]);
                        let b = self.b.ins().icmp_imm_s(IntCC::NotEqual, r, 0);
                        self.store(dest, b);
                        return Ok(());
                    }
                    StdFn::PathNormalize => {
                        self.clear(&[dest]);
                        let offset = self.offset(dest);
                        let index = self.b.ins().iconst(I64, i64::from((offset - 16) / 8));
                        let phdr = self.load(args[0]);
                        let status = self.call(
                            self.ids.path_normalize,
                            &[self.context, self.base, index, phdr, pos],
                        );
                        self.propagate(status);
                        return Ok(());
                    }
                    StdFn::PathCanonicalize => {
                        self.clear(&[dest]);
                        let scalar_addr = self.addr(dest, 0, 0);
                        let zero = self.b.ins().iconst(I64, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 8);
                        let slot = i64::from((self.placement.offset(dest, 1) - 16) / 8);
                        let index = self.b.ins().iconst(I64, slot);
                        let phdr = self.load(args[0]);
                        let status = self.call(
                            self.ids.path_canonicalize,
                            &[self.context, self.base, index, scalar_addr, phdr, pos],
                        );
                        self.propagate(status);
                        return Ok(());
                    }
                    StdFn::FsExists | StdFn::FsIsFile | StdFn::FsIsDir => {
                        let phdr = self.load(args[0]);
                        let kind = self.b.ins().iconst(
                            I64,
                            match op {
                                StdFn::FsExists => 0,
                                StdFn::FsIsFile => 1,
                                _ => 2,
                            },
                        );
                        let r = self.call(self.ids.fs_stat, &[phdr, kind]);
                        let b = self.b.ins().icmp_imm_s(IntCC::NotEqual, r, 0);
                        self.store(dest, b);
                        return Ok(());
                    }
                    StdFn::FsReadText | StdFn::FsListDir => {
                        self.clear(&[dest]);
                        let scalar_addr = self.addr(dest, 0, 0);
                        let zero = self.b.ins().iconst(I64, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 8);
                        let slot = i64::from((self.placement.offset(dest, 1) - 16) / 8);
                        let index = self.b.ins().iconst(I64, slot);
                        let phdr = self.load(args[0]);
                        let func = if matches!(op, StdFn::FsReadText) {
                            self.ids.fs_read_text
                        } else {
                            self.ids.fs_list_dir
                        };
                        let status = self.call(
                            func,
                            &[self.context, self.base, index, scalar_addr, phdr, pos],
                        );
                        self.propagate(status);
                        return Ok(());
                    }
                    StdFn::FsWriteText | StdFn::FsAppendText => {
                        self.clear(&[dest]);
                        let scalar_addr = self.addr(dest, 0, 0);
                        let zero = self.b.ins().iconst(I64, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 8);
                        let slot = i64::from((self.placement.offset(dest, 1) - 16) / 8);
                        let index = self.b.ins().iconst(I64, slot);
                        let phdr = self.load(args[0]);
                        let chdr = self.load(args[1]);
                        let append = self
                            .b
                            .ins()
                            .iconst(I64, i64::from(matches!(op, StdFn::FsAppendText)));
                        let status = self.call(
                            self.ids.fs_write_text,
                            &[
                                self.context,
                                self.base,
                                index,
                                scalar_addr,
                                phdr,
                                chdr,
                                append,
                                pos,
                            ],
                        );
                        self.propagate(status);
                        return Ok(());
                    }
                    StdFn::FsCreateDir
                    | StdFn::FsCreateDirAll
                    | StdFn::FsRemoveDir
                    | StdFn::FsRemoveFile => {
                        self.clear(&[dest]);
                        let scalar_addr = self.addr(dest, 0, 0);
                        let zero = self.b.ins().iconst(I64, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 8);
                        let slot = i64::from((self.placement.offset(dest, 1) - 16) / 8);
                        let index = self.b.ins().iconst(I64, slot);
                        let phdr = self.load(args[0]);
                        let kind = self.b.ins().iconst(
                            I64,
                            match op {
                                StdFn::FsCreateDir => 0,
                                StdFn::FsRemoveFile => 1,
                                StdFn::FsCreateDirAll => 2,
                                StdFn::FsRemoveDir => 3,
                                _ => unreachable!(),
                            },
                        );
                        let status = self.call(
                            self.ids.fs_dir_op,
                            &[self.context, self.base, index, scalar_addr, phdr, kind, pos],
                        );
                        self.propagate(status);
                        return Ok(());
                    }
                    StdFn::TimeSleepMs => {
                        let ms = self.load(args[0]);
                        let _ = self.call(self.ids.time_sleep_ms, &[ms]);
                        return Ok(());
                    }
                    StdFn::TimeNowUnix
                    | StdFn::TimeNowMs
                    | StdFn::TimeMonotonicMs
                    | StdFn::TimeMonotonicNs => {
                        let mode = self.b.ins().iconst(
                            I64,
                            match op {
                                StdFn::TimeNowUnix => 0,
                                StdFn::TimeNowMs => 1,
                                StdFn::TimeMonotonicMs => 2,
                                _ => 3,
                            },
                        );
                        let v = self.call(self.ids.time_now, &[mode]);
                        self.store(dest, v);
                        return Ok(());
                    }
                    StdFn::FsRename | StdFn::FsCopy => {
                        self.clear(&[dest]);
                        let scalar_addr = self.addr(dest, 0, 0);
                        let zero = self.b.ins().iconst(I64, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 8);
                        let slot = i64::from((self.placement.offset(dest, 1) - 16) / 8);
                        let index = self.b.ins().iconst(I64, slot);
                        let src = self.load(args[0]);
                        let dst = self.load(args[1]);
                        let kind = self
                            .b
                            .ins()
                            .iconst(I64, i64::from(matches!(op, StdFn::FsCopy)));
                        let status = self.call(
                            self.ids.fs_two_path_op,
                            &[
                                self.context,
                                self.base,
                                index,
                                scalar_addr,
                                src,
                                dst,
                                kind,
                                pos,
                            ],
                        );
                        self.propagate(status);
                        return Ok(());
                    }
                    StdFn::TimeFormatUtc => {
                        self.clear(&[dest]);
                        let offset = self.offset(dest);
                        let index = self.b.ins().iconst(I64, i64::from((offset - 16) / 8));
                        let secs = self.load(args[0]);
                        let status = self.call(
                            self.ids.time_format_utc,
                            &[self.context, self.base, index, secs, pos],
                        );
                        self.propagate(status);
                        return Ok(());
                    }
                    StdFn::RandNextInt => {
                        let v = self.call(self.ids.rand_next_int, &[]);
                        self.store(dest, v);
                        return Ok(());
                    }
                    StdFn::RandSeed => {
                        let s = self.load(args[0]);
                        let _ = self.call(self.ids.rand_seed, &[s]);
                        return Ok(());
                    }
                    StdFn::RandIntRange | StdFn::RandSeededIntRange => {
                        let lo = self.load(args[0]);
                        let hi = self.load(args[1]);
                        let seeded = self
                            .b
                            .ins()
                            .iconst(I64, i64::from(matches!(op, StdFn::RandSeededIntRange)));
                        let scratch = self.b.create_sized_stack_slot(StackSlotData::new(
                            StackSlotKind::ExplicitSlot,
                            8,
                            3,
                        ));
                        let out_addr = self.b.ins().stack_addr(I64, scratch, 0);
                        let status = self.call(
                            self.ids.rand_int_range,
                            &[self.context, lo, hi, out_addr, seeded, pos],
                        );
                        self.propagate(status);
                        let val = self.b.ins().stack_load(I64, I64, scratch, 0);
                        self.store(dest, val);
                        return Ok(());
                    }
                    StdFn::RandFloat01 => {
                        let bits = self.call(self.ids.rand_float01, &[]);
                        self.store(dest, bits);
                        return Ok(());
                    }
                    StdFn::ProcessRun | StdFn::ProcessOutput => {
                        self.clear(&[dest]);
                        let scalar_addr = self.addr(dest, 0, 0);
                        let zero = self.b.ins().iconst(I64, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 8);
                        let slot = i64::from((self.placement.offset(dest, 1) - 16) / 8);
                        let index = self.b.ins().iconst(I64, slot);
                        let prog = self.load(args[0]);
                        let argv_list = self.load(args[1]);
                        let capture = self
                            .b
                            .ins()
                            .iconst(I64, i64::from(matches!(op, StdFn::ProcessOutput)));
                        let status = self.call(
                            self.ids.process_exec,
                            &[
                                self.context,
                                self.base,
                                index,
                                scalar_addr,
                                prog,
                                argv_list,
                                capture,
                                pos,
                            ],
                        );
                        self.propagate(status);
                        return Ok(());
                    }
                    StdFn::ProcessOutputFull | StdFn::ProcessOutputTimeout => {
                        self.clear(&[dest]);
                        let scalar_addr = self.addr(dest, 0, 0);
                        let zero = self.b.ins().iconst(I64, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 8);
                        let slot_base = i64::from((self.placement.offset(dest, 1) - 16) / 8);
                        let slot0 = self.b.ins().iconst(I64, slot_base);
                        let slot1 = self.b.ins().iconst(I64, slot_base + 1);
                        let prog = self.load(args[0]);
                        let argv_list = self.load(args[1]);
                        let timeout = if args.len() == 3 {
                            self.load(args[2])
                        } else {
                            zero
                        };
                        let timed = self.b.ins().iconst(I64, i64::from(args.len() == 3));
                        let status = self.call(
                            self.ids.process_output_full,
                            &[
                                self.context,
                                self.base,
                                slot0,
                                slot1,
                                scalar_addr,
                                prog,
                                argv_list,
                                timeout,
                                timed,
                                pos,
                            ],
                        );
                        self.propagate(status);
                        return Ok(());
                    }
                    StdFn::CryptoBytesHex => {
                        self.clear(&[dest]);
                        let scalar_addr = self.addr(dest, 0, 0);
                        let zero = self.b.ins().iconst(I64, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 8);
                        let slot = i64::from((self.placement.offset(dest, 1) - 16) / 8);
                        let index = self.b.ins().iconst(I64, slot);
                        let count = self.load(args[0]);
                        let status = self.call(
                            self.ids.crypto_bytes_hex,
                            &[self.context, self.base, index, scalar_addr, count, pos],
                        );
                        self.propagate(status);
                        return Ok(());
                    }
                    StdFn::CryptoIntRange => {
                        self.clear(&[dest]);
                        let scalar_addr = self.addr(dest, 0, 0);
                        let zero = self.b.ins().iconst(I64, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 8);
                        let slot = i64::from((self.placement.offset(dest, 1) - 16) / 8);
                        let index = self.b.ins().iconst(I64, slot);
                        let lo = self.load(args[0]);
                        let hi = self.load(args[1]);
                        let status = self.call(
                            self.ids.crypto_int_range,
                            &[self.context, self.base, index, scalar_addr, lo, hi, pos],
                        );
                        self.propagate(status);
                        return Ok(());
                    }
                    StdFn::BridgeOpen => {
                        self.clear(&[dest]);
                        let scalar_addr = self.addr(dest, 0, 0);
                        let zero = self.b.ins().iconst(I64, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 8);
                        let slot = i64::from((self.placement.offset(dest, 1) - 16) / 8);
                        let index = self.b.ins().iconst(I64, slot);
                        let path = self.load(args[0]);
                        let status = self.call(
                            self.ids.bridge_open,
                            &[self.context, self.base, index, scalar_addr, path, pos],
                        );
                        self.propagate(status);
                        return Ok(());
                    }
                    StdFn::BridgeClose => {
                        self.clear(&[dest]);
                        let scalar_addr = self.addr(dest, 0, 0);
                        let zero = self.b.ins().iconst(I64, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 8);
                        let slot = i64::from((self.placement.offset(dest, 1) - 16) / 8);
                        let index = self.b.ins().iconst(I64, slot);
                        let lib = self.load(args[0]);
                        let status = self.call(
                            self.ids.bridge_close,
                            &[self.context, self.base, index, scalar_addr, lib, pos],
                        );
                        self.propagate(status);
                        return Ok(());
                    }
                    StdFn::BridgeCallInt
                    | StdFn::BridgeCallFloat
                    | StdFn::BridgeCallBool
                    | StdFn::BridgeCallStr
                    | StdFn::BridgeCallBytesHex
                    | StdFn::BridgeCallBytes => {
                        self.clear(&[dest]);
                        let scalar_addr = self.addr(dest, 0, 0);
                        let zero = self.b.ins().iconst(I64, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 8);
                        let slot = i64::from((self.placement.offset(dest, 1) - 16) / 8);
                        let index = self.b.ins().iconst(I64, slot);
                        let lib = self.load(args[0]);
                        let op_hdr = self.load(args[1]);
                        let handle = self.load(args[2]);
                        let arg_num = if matches!(op, StdFn::BridgeCallFloat) {
                            let fv = self.load(args[3]);
                            self.b.ins().bitcast(I64, MemFlagsData::new(), fv)
                        } else {
                            self.load(args[3])
                        };
                        let arg_str = self.load(args[4]);
                        let kind = self.b.ins().iconst(
                            I64,
                            match op {
                                StdFn::BridgeCallInt => 0,
                                StdFn::BridgeCallFloat => 1,
                                StdFn::BridgeCallBool => 2,
                                StdFn::BridgeCallStr => 3,
                                StdFn::BridgeCallBytesHex => 4,
                                _ => 5,
                            },
                        );
                        let status = self.call(
                            self.ids.bridge_call,
                            &[
                                self.context,
                                self.base,
                                index,
                                scalar_addr,
                                lib,
                                op_hdr,
                                handle,
                                arg_num,
                                arg_str,
                                kind,
                                pos,
                            ],
                        );
                        self.propagate(status);
                        return Ok(());
                    }
                    StdFn::JsonIsValid => {
                        let s = self.load(args[0]);
                        let res = self.call(self.ids.json_is_valid, &[s]);
                        let b = self.b.ins().ireduce(I8, res);
                        self.store(dest, b);
                        return Ok(());
                    }
                    StdFn::JsonEscape => {
                        let s = self.load(args[0]);
                        let slot = i64::from((self.offset(dest) - 16) / 8);
                        let index = self.b.ins().iconst(I64, slot);
                        let status = self.call(
                            self.ids.json_escape,
                            &[self.context, self.base, index, s, pos],
                        );
                        self.propagate(status);
                        return Ok(());
                    }
                    StdFn::JsonMinify => {
                        self.clear(&[dest]);
                        let scalar_addr = self.addr(dest, 0, 0);
                        let zero = self.b.ins().iconst(I64, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 8);
                        let slot = i64::from((self.placement.offset(dest, 1) - 16) / 8);
                        let index = self.b.ins().iconst(I64, slot);
                        let s = self.load(args[0]);
                        let status = self.call(
                            self.ids.json_minify,
                            &[self.context, self.base, index, scalar_addr, s, pos],
                        );
                        self.propagate(status);
                        return Ok(());
                    }
                    StdFn::JsonGetStr | StdFn::JsonGetInt | StdFn::JsonGetBool => {
                        self.clear(&[dest]);
                        let scalar_addr = self.addr(dest, 0, 0);
                        let zero = self.b.ins().iconst(I64, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 8);
                        let slot = i64::from((self.placement.offset(dest, 1) - 16) / 8);
                        let index = self.b.ins().iconst(I64, slot);
                        let doc = self.load(args[0]);
                        let key = self.load(args[1]);
                        let kind = self.b.ins().iconst(
                            I64,
                            match op {
                                StdFn::JsonGetStr => 0,
                                StdFn::JsonGetInt => 1,
                                _ => 2,
                            },
                        );
                        let status = self.call(
                            self.ids.json_get,
                            &[
                                self.context,
                                self.base,
                                index,
                                scalar_addr,
                                doc,
                                key,
                                kind,
                                pos,
                            ],
                        );
                        self.propagate(status);
                        return Ok(());
                    }
                    StdFn::AsyncSleep => {
                        let ms = self.load(args[0]);
                        let slot = i64::from((self.placement.offset(dest, 1) - 16) / 8);
                        let idx = self.b.ins().iconst(I64, slot);
                        let pos = self.b.ins().iconst(I64, inst.span.start as i64);
                        let status = self.call(
                            self.ids.task_sleep,
                            &[self.context, self.base, idx, ms, pos],
                        );
                        self.propagate(status);
                        return Ok(());
                    }
                    StdFn::AsyncYield => {
                        let slot = i64::from((self.placement.offset(dest, 1) - 16) / 8);
                        let idx = self.b.ins().iconst(I64, slot);
                        let pos = self.b.ins().iconst(I64, inst.span.start as i64);
                        let status =
                            self.call(self.ids.task_yield, &[self.context, self.base, idx, pos]);
                        self.propagate(status);
                        return Ok(());
                    }
                    StdFn::BytesEmpty => {
                        let slot = i64::from((self.offset(dest) - 16) / 8);
                        let index = self.b.ins().iconst(I64, slot);
                        let status =
                            self.call(self.ids.bytes_empty, &[self.context, self.base, index, pos]);
                        self.propagate(status);
                        return Ok(());
                    }
                    StdFn::BytesFromList => {
                        self.clear(&[dest]);
                        let scalar_addr = self.addr(dest, 0, 0);
                        let zero = self.b.ins().iconst(I64, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 8);
                        let slot = i64::from((self.placement.offset(dest, 1) - 16) / 8);
                        let index = self.b.ins().iconst(I64, slot);
                        let list = self.load(args[0]);
                        let status = self.call(
                            self.ids.bytes_from_list,
                            &[self.context, self.base, index, scalar_addr, list, pos],
                        );
                        self.propagate(status);
                        return Ok(());
                    }
                    StdFn::BytesToList => {
                        let slot = i64::from((self.offset(dest) - 16) / 8);
                        let index = self.b.ins().iconst(I64, slot);
                        let b = self.load(args[0]);
                        let status = self.call(
                            self.ids.bytes_to_list,
                            &[self.context, self.base, index, b, pos],
                        );
                        self.propagate(status);
                        return Ok(());
                    }
                    StdFn::BytesFromStr => {
                        let slot = i64::from((self.offset(dest) - 16) / 8);
                        let index = self.b.ins().iconst(I64, slot);
                        let s = self.load(args[0]);
                        let status = self.call(
                            self.ids.bytes_clone,
                            &[self.context, self.base, index, s, pos],
                        );
                        self.propagate(status);
                        return Ok(());
                    }
                    StdFn::BytesToUtf8 => {
                        self.clear(&[dest]);
                        let scalar_addr = self.addr(dest, 0, 0);
                        let zero = self.b.ins().iconst(I64, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 8);
                        let slot = i64::from((self.placement.offset(dest, 1) - 16) / 8);
                        let index = self.b.ins().iconst(I64, slot);
                        let b = self.load(args[0]);
                        let status = self.call(
                            self.ids.bytes_to_utf8,
                            &[self.context, self.base, index, scalar_addr, b, pos],
                        );
                        self.propagate(status);
                        return Ok(());
                    }
                    StdFn::BytesLen => {
                        let b = self.load(args[0]);
                        let res = self.call(self.ids.bytes_len, &[b]);
                        let len64 = self.b.ins().sextend(I64, res);
                        self.store(dest, len64);
                        return Ok(());
                    }
                    StdFn::BytesAt => {
                        let b = self.load(args[0]);
                        let idx = self.load(args[1]);
                        let off = self.offset(dest);
                        let out_addr = self.b.ins().stack_addr(I64, self.frame, off);
                        let status =
                            self.call(self.ids.bytes_at, &[self.context, b, idx, out_addr]);
                        self.propagate(status);
                        return Ok(());
                    }
                    StdFn::BytesGetOpt => {
                        let scalar_addr = self.addr(dest, 0, 0);
                        let b = self.load(args[0]);
                        let idx = self.load(args[1]);
                        let _ = self.call(self.ids.bytes_get_opt, &[b, idx, scalar_addr]);
                        return Ok(());
                    }
                    StdFn::BytesSlice => {
                        let slot = i64::from((self.offset(dest) - 16) / 8);
                        let index = self.b.ins().iconst(I64, slot);
                        let b = self.load(args[0]);
                        let start = self.load(args[1]);
                        let end = self.load(args[2]);
                        let status = self.call(
                            self.ids.bytes_slice,
                            &[self.context, self.base, index, b, start, end, pos],
                        );
                        self.propagate(status);
                        return Ok(());
                    }
                    StdFn::EncBase64Encode | StdFn::EncHexEncode | StdFn::EncUrlEncode => {
                        let slot = i64::from((self.offset(dest) - 16) / 8);
                        let index = self.b.ins().iconst(I64, slot);
                        let inp = self.load(args[0]);
                        let mode = self.b.ins().iconst(
                            I64,
                            match op {
                                StdFn::EncBase64Encode => 0,
                                StdFn::EncHexEncode => 1,
                                _ => 2,
                            },
                        );
                        let status = self.call(
                            self.ids.enc_encode,
                            &[self.context, self.base, index, inp, mode, pos],
                        );
                        self.propagate(status);
                        return Ok(());
                    }
                    StdFn::EncBase64Decode | StdFn::EncHexDecode | StdFn::EncUrlDecode => {
                        self.clear(&[dest]);
                        let scalar_addr = self.addr(dest, 0, 0);
                        let zero = self.b.ins().iconst(I64, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 8);
                        let slot = i64::from((self.placement.offset(dest, 1) - 16) / 8);
                        let index = self.b.ins().iconst(I64, slot);
                        let inp = self.load(args[0]);
                        let mode = self.b.ins().iconst(
                            I64,
                            match op {
                                StdFn::EncBase64Decode => 0,
                                StdFn::EncHexDecode => 1,
                                _ => 2,
                            },
                        );
                        let status = self.call(
                            self.ids.enc_decode,
                            &[self.context, self.base, index, scalar_addr, inp, mode, pos],
                        );
                        self.propagate(status);
                        return Ok(());
                    }
                    StdFn::CryptoBytes => {
                        self.clear(&[dest]);
                        let scalar_addr = self.addr(dest, 0, 0);
                        let zero = self.b.ins().iconst(I64, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 8);
                        let slot = i64::from((self.placement.offset(dest, 1) - 16) / 8);
                        let index = self.b.ins().iconst(I64, slot);
                        let n = self.load(args[0]);
                        let status = self.call(
                            self.ids.crypto_bytes,
                            &[self.context, self.base, index, scalar_addr, n, pos],
                        );
                        self.propagate(status);
                        return Ok(());
                    }
                    StdFn::FsReadBytes => {
                        self.clear(&[dest]);
                        let scalar_addr = self.addr(dest, 0, 0);
                        let zero = self.b.ins().iconst(I64, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 8);
                        let slot = i64::from((self.placement.offset(dest, 1) - 16) / 8);
                        let index = self.b.ins().iconst(I64, slot);
                        let p = self.load(args[0]);
                        let status = self.call(
                            self.ids.fs_read_bytes,
                            &[self.context, self.base, index, scalar_addr, p, pos],
                        );
                        self.propagate(status);
                        return Ok(());
                    }
                    StdFn::FsWriteBytes => {
                        self.clear(&[dest]);
                        let scalar_addr = self.addr(dest, 0, 0);
                        let zero = self.b.ins().iconst(I64, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 0);
                        self.b
                            .ins()
                            .store(MemFlagsData::trusted(), zero, scalar_addr, 8);
                        let slot = i64::from((self.placement.offset(dest, 1) - 16) / 8);
                        let index = self.b.ins().iconst(I64, slot);
                        let p = self.load(args[0]);
                        let data = self.load(args[1]);
                        let status = self.call(
                            self.ids.fs_write_bytes,
                            &[self.context, self.base, index, scalar_addr, p, data, pos],
                        );
                        self.propagate(status);
                        return Ok(());
                    }
                }
            }
            Op::Unary(op, x) => {
                let a = self.load(*x);
                if *op == Kind::Bang {
                    self.b.ins().bxor_imm_u(a, 1)
                } else if self.f.locals[*x] == Type::Float {
                    self.b.ins().fneg(a)
                } else {
                    let min = self.b.ins().icmp_imm_s(IntCC::Equal, a, i64::MIN);
                    self.guard(min, Failure::Overflow(at));
                    self.b.ins().ineg(a)
                }
            }
            Op::Binary(op, x, y) => {
                if matches!(self.f.locals[*x], Type::Str | Type::Bytes) {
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
                } else if self.f.locals[*x] == Type::Float {
                    let a = self.load(*x);
                    let b = self.load(*y);
                    self.binary_float(*op, a, b)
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
    fn binary_float(&mut self, op: Kind, a: Value, b: Value) -> Value {
        use Kind::*;
        match op {
            Plus => self.b.ins().fadd(a, b),
            Minus => self.b.ins().fsub(a, b),
            Star => self.b.ins().fmul(a, b),
            Slash => self.b.ins().fdiv(a, b),
            Eq => self.b.ins().fcmp(FloatCC::Equal, a, b),
            Ne => self.b.ins().fcmp(FloatCC::NotEqual, a, b),
            Lt => self.b.ins().fcmp(FloatCC::LessThan, a, b),
            Le => self.b.ins().fcmp(FloatCC::LessThanOrEqual, a, b),
            Gt => self.b.ins().fcmp(FloatCC::GreaterThan, a, b),
            Ge => self.b.ins().fcmp(FloatCC::GreaterThanOrEqual, a, b),
            _ => unreachable!("validated float operator"),
        }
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
    fn emission_checks_structure_and_collecting_aliases() {
        use kurumi_compiler::{check, mir};
        let mut program = mir::lower(&check("test", br#"fn main(){print("a"+"b")}"#)).unwrap();
        let entry = program.entry;
        let inst = &mut program.functions[entry].blocks[0].instructions;
        // Preserve definite initialization while aliasing a concatenation operand.
        inst[2].dest = 0;
        inst[3].op = Op::Print(0);
        program.validate().unwrap();
        assert!(matches!(
            program.functions[entry].root_plan(&program.layouts),
            Err(CompileError::Internal(_))
        ));
        for release in [false, true] {
            assert!(
                matches!(object(&program,release),Err(CompileError::Internal(message)) if message=="collecting result aliases an input")
            );
        }
        program.functions[entry].blocks[0].instructions[3].op = Op::Print(usize::MAX);
        assert!(matches!(program.validate(), Err(CompileError::Internal(_))));
        assert!(
            matches!(object(&program,false),Err(CompileError::Internal(message)) if message.contains("invalid or uninitialized local"))
        );
    }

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
