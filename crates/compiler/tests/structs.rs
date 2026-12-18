use kurumi_compiler::{CompileError, Type, check, mir, parse};

fn valid(s: &str) -> mir::Program {
    let a = check("case", s.as_bytes());
    assert!(a.diagnostics.is_empty(), "{:?}", a.diagnostics);
    mir::lower(&a).unwrap()
}

#[test]
fn nominal_fields_and_reserved_names() {
    valid("fn main(){let a: T=T(v: (),)\nreturn a.v} struct T{v:unit,}");
    for (source, code, token) in [
        ("struct A{x:A}", "K1101", "A"),
        ("struct A{x:B} struct B{y:A}", "K1101", "A"),
        ("struct A{x:int,x:int}", "K1102", "x"),
        ("struct A{} fn A(){}", "K1002", "A"),
        ("struct A{x:int} fn f(){let p=A()}", "K1102", "A"),
        ("struct A{x:int} fn f(){let p=A(x:1,x:2)}", "K1102", "x"),
        ("struct A{x:int} fn f(){let p=A(x:false)}", "K1001", "false"),
        ("struct A{} struct B{} fn f(){let a:A=B()}", "K1001", "B()"),
        ("struct A{} fn f(){let x=A().bad}", "K1102", "bad"),
        ("struct A{} fn f(){let x=A()==A()}", "K1011", "=="),
        ("fn f(){let x: T=1}", "K1003", "T"),
        ("fn f(){let x=print(s:1)}", "K1102", "print"),
        ("fn match(){}", "K1100", "match"),
        ("fn f(Some:int){}", "K1100", "Some"),
        ("fn f(){let Option=1}", "K1100", "Option"),
    ] {
        let src = format!("{source} fn main(){{}}");
        let a = check("case", src.as_bytes());
        assert!(
            a.diagnostics
                .iter()
                .any(|d| d.code == code && &src[d.span.start..d.span.end] == token),
            "{source}: {:?}",
            a.diagnostics
        );
    }
    for s in [
        "struct T{x:int y:int}",
        "fn f(){let p=T(a:1 b:2)}",
        "fn f(){p.x=1}",
        "fn f(){let x=p.\nx}",
        "fn f(){let p=T(a:1,",
    ] {
        let src = format!("{s}\nstruct Good{{}} fn main(){{}}");
        let a = parse("case", src.as_bytes());
        assert!(!a.diagnostics.is_empty(), "{s}");
        assert_eq!(
            a.ast.nodes[*a.ast.roots.last().unwrap()].span.start,
            src.find("fn main").unwrap()
        );
    }
}

fn fields(n: usize, ty: &str) -> String {
    (0..n)
        .map(|i| format!("x{i}:{ty}"))
        .collect::<Vec<_>>()
        .join(",")
}

#[test]
fn split_layout_and_bounds() {
    let p = valid("struct B{h:unit,a:A,b:bool,c:str} struct A{x:str,y:int,z:str} fn main(){}");
    let b = &p.layouts[0];
    assert_eq!(b.width, [2, 3]);
    assert_eq!(
        b.fields.iter().map(|f| f.offset).collect::<Vec<_>>(),
        [[0, 0], [0, 0], [1, 2], [2, 2]]
    );
    for n in 63..=65 {
        let src = format!("struct A{{{}}}fn main(){{}}", fields(n, "int"));
        assert_eq!(check("a", src.as_bytes()).diagnostics.is_empty(), n <= 64);
    }
    let mut dag = "struct S0{x:unit}fn main(){}".to_owned();
    for i in 1..=32 {
        dag += &format!("struct S{i}{{{}}}", fields(64, &format!("S{}", i - 1)));
        if i >= 30 {
            let a = check("a", dag.as_bytes());
            if i == 32 {
                assert_eq!(a.diagnostics[0].code, "K0199");
            } else {
                assert_eq!(a.semantics.unwrap().layouts[i].width, [0, 0]);
            }
        }
    }
    for n in 255..=257 {
        let extra = if n == 257 { "last:int," } else { "" };
        let src = format!(
            "struct A{{{}}}struct B{{{},tail:C,{extra}}}struct C{{{}}}fn main(){{}}",
            fields(64, "str"),
            fields(3, "A"),
            fields((n - 192).min(64), "int")
        );
        if n < 257 {
            assert_eq!(valid(&src).layouts[1].width, [n - 192, 192]);
        } else {
            assert_eq!(check("a", src.as_bytes()).diagnostics[0].code, "K0199");
        }
    }
}

#[test]
fn native_limits_and_invalid_ranges() {
    let mut p = valid("struct V{x:int,y:str}fn main(){}fn f(){}");
    for n in 255..=257 {
        let f = &mut p.functions[1];
        f.locals = vec![Type::Struct(0); n / 2];
        if n % 2 == 1 {
            f.locals.push(Type::Int);
        }
        f.arity = f.locals.len();
        assert_eq!(p.validate().is_ok(), n <= 256);
    }
    for n in 16383..=16385 {
        let f = &mut p.functions[1];
        f.arity = 0;
        f.locals = vec![Type::Struct(0); n / 2];
        if n % 2 == 1 {
            f.locals.push(Type::Int);
        }
        assert_eq!(p.validate().is_ok(), n <= 16384);
    }
    p.layouts[0].fields[1].offset = [0, 0];
    assert!(matches!(p.validate(), Err(CompileError::Internal(_))));
}

#[test]
fn aggregate_alias_and_type_budget() {
    let mut p =
        valid("struct S{v:str} fn id(s:S)->S{return s} fn main(){var p=S(v:\"x\")\np=id(p)}");
    let block = &mut p.functions[1].blocks[0];
    let call = block
        .instructions
        .iter_mut()
        .find(|i| matches!(i.op, mir::Op::Call(..)))
        .unwrap();
    let mir::Op::Call(_, args) = &call.op else {
        unreachable!()
    };
    call.dest = args[0];
    assert!(matches!(p.validate(),Err(CompileError::Internal(msg)) if msg.contains("aliases")));
    // A source file hits the token limit before 65,532 empty declarations.
    // Exercise the canonical table ceiling independently through MIR validation.
    let mut p = valid("struct S{}fn main(){}");
    for n in 65535..=65537 {
        p.layouts.resize(n - 4, p.layouts[0].clone());
        assert_eq!(p.validate().is_ok(), n <= 65536);
    }
}

#[test]
fn depth_limit_and_early_recovery() {
    let s = format!(
        "fn main(){{let p={}(1){}}}",
        "X(v:".repeat(126),
        ")".repeat(126)
    );
    assert!(parse("d", s.as_bytes()).diagnostics.is_empty());
    let a = check(
        "d",
        s.replace("fn main", "struct X{v:int} fn main").as_bytes(),
    )
    .diagnostics;
    assert_eq!(a.last().unwrap().code, "K0199");
    let s = format!("fn main(){{let p=x{}}}", ".x".repeat(128));
    assert_eq!(parse("d", s.as_bytes()).diagnostics[0].code, "K0199");
}
