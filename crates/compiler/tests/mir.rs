use kurumi_compiler::{
    CompileError, Span, Type, check,
    mir::{self, Block, Exit, Function, Instruction, Op, Program},
    parse,
};

#[test]
fn requires_clean_semantics() {
    for a in [
        parse("a", b"fn main(){}"),
        check("a", b"fn main(){bad()}"),
        check("a", b"fn main("),
    ] {
        assert!(matches!(mir::lower(&a), Err(CompileError::Internal(_))));
    }
}

#[test]
fn reads_require_initialization_on_every_predecessor() {
    let mut p = Program {
        sources: vec![],
        layouts: vec![],
        entry: 0,
        async_entry: false,
        functions: vec![Function {
            is_closure: false,
            is_async_poll: false,
            arity: 0,
            result: Type::Unit,
            locals: vec![Type::Bool, Type::Bool],
            blocks: vec![
                Block {
                    instructions: vec![Instruction {
                        dest: 0,
                        op: Op::Bool(true),
                        span: Span::default(),
                    }],
                    exit: Some(Exit::Branch(0, 1, 2)),
                },
                Block {
                    instructions: vec![Instruction {
                        dest: 1,
                        op: Op::Copy(0),
                        span: Span::default(),
                    }],
                    exit: Some(Exit::Jump(2)),
                },
                Block {
                    instructions: vec![Instruction {
                        dest: 0,
                        op: Op::Copy(1),
                        span: Span::default(),
                    }],
                    exit: Some(Exit::Return(None)),
                },
            ],
        }],
    };
    assert_eq!(
        p.validate(),
        Err(CompileError::Internal(
            "MIR validation failed: invalid or uninitialized local".into()
        ))
    );
    p.functions[0].blocks[0].instructions.push(Instruction {
        dest: 1,
        op: Op::Bool(false),
        span: Span::default(),
    });
    p.validate().unwrap();
    for exit in [
        None,
        Some(Exit::Jump(0)),
        Some(Exit::Jump(3)),
        Some(Exit::Return(Some(1))),
    ] {
        p.functions[0].blocks[2].exit = exit;
        assert!(p.validate().is_err());
    }
}

#[test]
fn invalid_instructions_and_call_edges() {
    let mut p = mir::lower(&check("a", b"fn main(){let x=1}fn f(x:int)->int{return x}")).unwrap();
    for op in [
        Op::Call(2, vec![]),
        Op::Call(1, vec![]),
        Op::Call(1, vec![999]),
        Op::Print(0),
        Op::Bool(true),
    ] {
        p.functions[0].blocks[0].instructions[1].op = op;
        assert!(p.validate().is_err());
    }
}

#[test]
fn native_limits_are_enforced_before_codegen() {
    let mut p = mir::lower(&check("a", b"fn main(){}fn f(){}")).unwrap();
    p.functions[1].locals = vec![Type::Int; 16384];
    p.functions[1].arity = 256;
    p.validate().unwrap();
    p.functions[1].arity += 1;
    assert!(matches!(p.validate(), Err(CompileError::Limit(_))));
    p.functions[1].arity = 0;
    p.functions[1].locals.push(Type::Bool);
    assert!(matches!(p.validate(), Err(CompileError::Limit(_))));
    p.functions[1].locals.clear();
    p.functions[1].blocks = (0..4096)
        .map(|i| Block {
            instructions: Vec::new(),
            exit: Some(if i == 4095 {
                Exit::Return(None)
            } else {
                Exit::Jump(i + 1)
            }),
        })
        .collect();
    p.validate().unwrap();
    p.functions[1].blocks.push(Block::default());
    assert!(matches!(p.validate(), Err(CompileError::Limit(_))));
}

#[test]
fn collecting_output_must_not_overwrite_an_argument() {
    let mut p = mir::lower(&check("a", br#"fn main(){print("a"+"b")}"#)).unwrap();
    let f = &mut p.functions[0];
    let plan = f.root_plan(&p.layouts).unwrap();
    assert_eq!(plan[0].after, [vec![], vec![], vec![0, 1], vec![2]]);
    f.blocks[0].instructions[2].dest = 0;
    assert!(matches!(
        f.root_plan(&p.layouts),
        Err(CompileError::Internal(_))
    ));
}
