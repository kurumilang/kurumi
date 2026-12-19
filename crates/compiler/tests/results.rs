use kurumi_compiler::{
    CompileError, Type, check,
    mir::{self, Exit, Op},
};

fn valid(src: &str) -> mir::Program {
    let a = check("case", src.as_bytes());
    assert!(a.diagnostics.is_empty(), "{src}: {:?}", a.diagnostics);
    mir::lower(&a).unwrap()
}

#[test]
fn result_identity_and_variant_widths() {
    let p=valid("struct S{a:Result<i64,str>,b:Result<int,str>,c:Result<str,int>,d:Result<unit,unit>,e:Result<str?,Result<unit,str>>?}
    fn f(x:Result<int,i64>)->Result<str,int>{let v=x?\nreturn Ok(\"a\")}
    fn main(){let s=S(a:Ok(1),b:Err(\"e\"),c:Ok(\"c\"),d:Err(()),e:Some(Ok(None)))}");
    let fields = &p.layouts[0].fields;
    assert_eq!(fields[0].ty, fields[1].ty);
    assert_ne!(fields[0].ty, fields[2].ty);
    for (field, width) in fields.iter().zip([[2, 1], [2, 1], [2, 1], [1, 0], [3, 1]]) {
        assert_eq!(field.ty.width(&p.layouts), width);
    }
    let Type::Result(i) = fields[0].ty else {
        panic!()
    };
    assert!(p.layouts[i].fields.iter().all(|f| f.offset == [1, 0]));
}

#[test]
fn statements_context_and_error_types() {
    let p = valid(
        "fn f(x:Result<unit,str>,y:Result<Result<unit,str>,str>)->Result<int,str>{
    x?
    (y)??
    Ok(())?
    let n:int=Ok(2)?
    return Ok(n)
    }fn main(){}",
    );
    let f = &p.functions[0];
    let outputs: Vec<_> = f
        .blocks
        .iter()
        .flat_map(|b| &b.instructions)
        .filter(|i| matches!(i.op, Op::Propagate(_)))
        .map(|i| i.dest)
        .collect();
    assert_eq!(outputs, [f.arity; 5]);
    for (stmt, code, at) in [
        ("a?", "K1001", "a?"),
        ("Ok(42)?", "K1001", "42"),
        ("wrong?", "K1106", "?"),
        ("Some(1)?", "K1106", "?"),
        ("let x=Err(1)", "K1104", "Err"),
        ("let x=Ok(())?", "K1104", "Ok"),
        ("let x:Result<int>=Ok(1)", "K1103", "Result<int>"),
        ("let x:Result<int,str>=Ok()", "K1103", "Ok"),
        ("let x=match a {Ok(v)=>Ok(v),Err(e)=>Err(e)}", "K1104", "Ok"),
        ("match a {Ok(v)=>(),Ok(_)=>(),Err(_)=>()}", "K1105", "Ok"),
        ("match a {Some(_)=>(),Err(_)=>()}", "K1105", "Some"),
        ("match a {Ok(_)=>()}", "K1105", "match a {Ok(_)=>()}"),
        ("match a {Ok(a)=>(),Err(_)=>()}", "K1002", "a"),
        ("match a {Ok(v)=>{v=1},Err(_)=>()}", "K1005", "v"),
        ("let x=a==a", "K1011", "=="),
    ] {
        let src = format!(
            "fn f(a:Result<int,str>,wrong:Result<unit,int>)->Result<unit,str>{{{stmt}\nreturn Ok(())}}fn main(){{}}"
        );
        let a = check("case", src.as_bytes());
        assert!(
            a.diagnostics
                .iter()
                .any(|d| d.code == code && &src[d.span.start..d.span.end] == at),
            "{stmt}: {:?}",
            a.diagnostics
        );
    }
    for (src, code) in [
        ("fn main()->Result<unit,str>{return Ok(())}", "K1008"),
        ("fn main(){let x:Result<unit,int>=Ok(())\nx?}", "K1106"),
        (
            "fn f(x:Result<unit,int>)->Result<unit,int>{x?}fn main(){}",
            "K1009",
        ),
        ("fn main(){1+1}", "K0101"),
        ("fn main(){(print(\"x\"))}", "K0101"),
        ("fn main(){let x=1\nx\n?}", "K0101"),
        ("struct S{v:Result<unit,S>}fn main(){}", "K1101"),
    ] {
        assert!(
            check("case", src.as_bytes())
                .diagnostics
                .iter()
                .any(|d| d.code == code),
            "{src}"
        );
    }
}

#[test]
fn return_edges_and_independent_diagnostics() {
    let src = "fn f(x:Result<int,str>)->Result<int,str>{let y=match x {Ok(v)=>{return Ok(v)},Err(e)=>{return Err(e)}}?\nreturn Ok(1)}fn main(){}";
    let a = check("case", src.as_bytes());
    assert_eq!(
        a.diagnostics.iter().map(|d| d.code).collect::<Vec<_>>(),
        ["K1104", "K1010"]
    );
    let src = "fn f(x:Result<int,str>)->Result<int,str>{let y:int=match x {Ok(v)=>{return Ok(v)},Err(e)=>{return Err(e)}}?}fn main(){}";
    let p = valid(src);
    assert!(
        !p.functions[0]
            .blocks
            .iter()
            .flat_map(|b| &b.instructions)
            .any(|i| matches!(i.op, Op::Propagate(_)))
    );
    let src = "fn main(){match missing? {Ok(v)=>print(v),Ok(_)=>unknown()}}";
    let a = check("case", src.as_bytes());
    assert_eq!(
        a.diagnostics.iter().map(|d| d.code).collect::<Vec<_>>(),
        ["K1105", "K1003", "K1106", "K1105", "K1003"]
    );
}

#[test]
fn propagation_requires_guarded_disjoint_storage() {
    let src = "fn f(x:Result<int,str>)->Result<int,str>{return Ok(x?)}fn main(){}";
    let mut p = valid(src);
    let f = &mut p.functions[0];
    let Some(Exit::Branch(_, a, b)) = &mut f.blocks[0].exit else {
        panic!()
    };
    std::mem::swap(a, b);
    assert!(p.validate().is_err());
    let mut p = valid(src);
    p.functions[0].blocks[1].instructions[0].dest = 0;
    assert!(p.validate().is_err());
    let mut p = valid(src);
    p.layouts[0].fields[1].offset = [2, 0];
    assert!(p.validate().is_err());
    let mut p = valid(src);
    p.layouts[0].width = [2, 0];
    assert!(p.validate().is_err());
}

#[test]
fn return_scratch_counts_once_at_frame_boundary() {
    let src = "fn f(x:Result<unit,str>)->Result<unit,str>{x?\nx?\nreturn Ok(())}fn main(){}";
    let mut p = valid(src);
    let f = &p.functions[0];
    assert_eq!(f.locals.iter().filter(|&&t| t == f.result).count(), 3);
    let locals = f.locals.len();
    let words: usize = f
        .locals
        .iter()
        .map(|t| t.width(&p.layouts).iter().sum::<usize>())
        .sum();
    for total in 16383..=16385 {
        let f = &mut p.functions[0];
        f.locals.resize(locals + total - words, Type::Int);
        if total > 16384 {
            assert!(matches!(p.validate(), Err(CompileError::Limit(_))))
        } else {
            p.validate().unwrap();
        }
    }
}

#[test]
fn result_bounds_and_combined_variant_capacity() {
    for count in 31..=33 {
        let ty = format!("{}unit{}", "Result<".repeat(count), ",unit>".repeat(count));
        let src = format!("fn f(x:{ty}){{}}fn main(){{}}");
        let a = check("case", src.as_bytes());
        assert_eq!(
            a.diagnostics.first().map(|d| d.code),
            (count > 32).then_some("K0199")
        );
    }
    for n in 62..=64 {
        let fields = |n, ty: &str| (0..n).map(|i| format!("x{i}:{ty},")).collect::<String>();
        let src = format!(
            "struct A{{{}}}struct B{{{}}}struct C{{{}}}
        struct X{{a:A,b:A}}struct Y{{b:B,c:C}}
        fn f(x:Result<X,Y>){{}}fn main(){{}}",
            fields(64, "int"),
            fields(64, "str"),
            fields(n, "str")
        );
        let a = check("case", src.as_bytes());
        assert_eq!(
            a.diagnostics.first().map(|d| d.code),
            (n == 64).then_some("K0199")
        );
        if n < 64 {
            let p = mir::lower(&a).unwrap();
            assert_eq!(p.functions[0].locals[0].width(&p.layouts), [129, n + 64]);
        }
    }
}

#[test]
fn stage_before_reverse_cleanup_and_no_later_poll() {
    let mut p = valid(
        r#"fn take(a:str,b:str,x:unit)->unit{return ()}
    fn f(x:Result<unit,str>)->Result<int,str>{
        take("A","B",x?)
        return Ok(2)
    }
    fn main(){}"#,
    );
    let f = &mut p.functions[1];
    let plans = f.root_plan(&p.layouts).unwrap();
    let block = &mut f.blocks[1];
    assert!(matches!(block.instructions[0].op, Op::Propagate(0)));
    assert_eq!(block.instructions[0].dest, 1);
    assert_eq!(plans[1].after, [vec![0], vec![3], vec![2]]);
    assert!(matches!(block.exit, Some(Exit::Return(Some(1)))));
    block.instructions[1].op = Op::Str("late".into());
    assert!(matches!(p.validate(),Err(CompileError::Internal(s)) if s.contains("after staging")));
}

#[test]
fn reject_mismatched_error_edges_and_argument_overflow() {
    let mut p = valid(
        "fn f(x:Result<int,str>)->Result<int,str>{return Ok(x?)}fn g(y:Result<int,int>){}fn main(){}",
    );
    p.functions[0].locals[0] = p.functions[1].locals[0];
    assert!(
        matches!(p.validate(),Err(CompileError::Internal(s)) if s.contains("incompatible propagation"))
    );
    for words in 255..=257 {
        let params = (0..words - 2)
            .map(|i| format!(",a{i}:int"))
            .collect::<String>();
        let src =
            format!("fn f(x:Result<bool,str>{params})->Result<bool,str>{{return x}}fn main(){{}}");
        let a = check("case", src.as_bytes());
        assert!(a.diagnostics.is_empty());
        let p = mir::lower(&a);
        if words > 256 {
            assert!(matches!(p,Err(CompileError::Limit(s)) if s.starts_with("K1110")));
        } else {
            p.unwrap();
        }
    }
}

#[test]
fn propagation_syntax_depth_and_recovery() {
    for count in 126..=128 {
        let src = format!("fn f(){{x{}}}", "?".repeat(count));
        let a = kurumi_compiler::parse("case", src.as_bytes());
        assert_eq!(
            a.diagnostics.first().map(|d| d.code),
            (count > 127).then_some("K0199")
        );
    }
    for invalid in ["let x:Result<int,", "match x{Err(e)=>", "x?+", "x?."] {
        let src = format!("fn bad(){{{invalid}\nfn good(){{}}");
        let a = check("case", src.as_bytes());
        assert!(!a.diagnostics.is_empty());
        assert_eq!(
            a.ast.nodes[*a.ast.roots.last().unwrap()].span.start,
            src.find("fn good").unwrap()
        );
    }
}
