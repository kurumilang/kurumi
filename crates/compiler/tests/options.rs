use kurumi_compiler::{
    Type, check,
    mir::{self, Exit, Op},
};

fn valid(src: &str) -> mir::Program {
    let a = check("option", src.as_bytes());
    assert!(a.diagnostics.is_empty(), "{src}: {:?}", a.diagnostics);
    mir::lower(&a).unwrap()
}

#[test]
fn canonical_payloads_and_context() {
    let p = valid(
        "struct S{a:str??,b:Option<Option<str>>,c:unit?}
    fn f(x:i64?)->Option<int>{return x}
    fn main(){var s=S(a:Some(None),b:None,c:Some(()))
    let a:Option<int>=f(None)
    s=S(a:s.b,b:(None),c:None)
    match a {Some(_)=>(),None=>{}}}",
    );
    let fields = &p.layouts[0].fields;
    assert_eq!(fields[0].ty, fields[1].ty);
    assert_eq!(p.layouts[0].width, [5, 2]);
    assert_eq!(fields[2].ty.width(&p.layouts), [1, 0]);
    assert_eq!(p.functions[0].result, p.functions[0].locals[0]);
    assert_eq!(p.layouts.len(), 5);
}

#[test]
fn invalid_options_and_patterns() {
    for (body, code) in [
        ("let a=None", "K1104"),
        ("let a=Some(None)", "K1104"),
        ("let a=match x {Some(v)=>Some(v),None=>None}", "K1104"),
        ("let a=Some()", "K1103"),
        ("let a=None()", "K1103"),
        ("let a:Option<int,str>=None", "K1103"),
        ("let a:Option=None", "K1103"),
        ("let a:int?=1", "K1001"),
        ("let a=Some(1)==Some(1)", "K1011"),
        ("match x {Some(v)=>{v=1},None=>()}", "K1005"),
        ("match x {Some(x)=>(),None=>()}", "K1002"),
        ("match x {Some(_)=>()}", "K1105"),
        ("match x {Some(_)=>(),None=>(),None=>()}", "K1105"),
        ("match x {Some(_)=>1,None=>()}", "K1001"),
        ("match x {Some(Some(y))=>(),None=>()}", "K0101"),
        ("let y=match x {Some(v)=>v,None=>false}", "K1001"),
        ("match x {Some(_)=>(),None=>()}\nlet y=_", "K1003"),
        ("match x {Some(_)=>() None=>()}", "K0101"),
    ] {
        let src = format!("fn main(){{let x=Some(1)\n{body}}}");
        let a = check("option", src.as_bytes());
        assert!(
            a.diagnostics.iter().any(|d| d.code == code),
            "{body}: {:?}",
            a.diagnostics
        );
    }
}

const RETURNS: &str = "match x {Some(v)=>{return v},None=>{return 1}}";
#[test]
fn diverging_matches_require_context_and_emit_no_join() {
    for expr in [
        format!("let y={RETURNS}"),
        format!("match {RETURNS} {{Some(y)=>(),None=>()}}"),
        format!("return {RETURNS}+1"),
    ] {
        let src = format!("fn f(x:int?)->int{{{expr}}}fn main(){{}}");
        let a = check("case", src.as_bytes());
        let d = a.diagnostics.iter().find(|d| d.code == "K1104").unwrap();
        assert_eq!(&src[d.span.start..d.span.end], RETURNS);
    }
    for expr in [
        format!("let y:str?={RETURNS}"),
        format!("if {RETURNS} {{}}"),
        format!("return -{RETURNS}"),
        format!("return {RETURNS}*2"),
    ] {
        let p = valid(&format!("fn f(x:int?)->int{{{expr}}}fn main(){{}}"));
        let f = &p.functions[0];
        assert_eq!(f.blocks.len(), 3);
        assert_eq!(f.locals.len(), 4);
        assert!(
            f.blocks[1..]
                .iter()
                .all(|b| matches!(b.exit, Some(Exit::Return(_))))
        );
    }
    let src = format!("fn f(x:int?)->int{{let y:int={RETURNS}\nreturn 2}}fn main(){{}}");
    assert_eq!(check("case", src.as_bytes()).diagnostics[0].code, "K1010");
    let src = format!("fn f(x:int?)->int{{let y=false && {RETURNS}}}fn main(){{}}");
    assert_eq!(check("case", src.as_bytes()).diagnostics[0].code, "K1009");
    valid("fn f(x:int?)->int{return match x {Some(v)=>v,None=>{return 4}}}fn main(){}");
    valid(&format!(
        "fn f(x:int?)->int{{let y=match x {{Some(_)=>({RETURNS}),None=>1}}\nreturn y}}fn main(){{}}"
    ));
    let src = format!(
        "fn f(x:int?)->int{{return g({RETURNS},false)}}fn g(a:str,b:int)->int{{return b}}fn main(){{}}"
    );
    let a = check("case", src.as_bytes());
    assert_eq!(a.diagnostics[0].code, "K1001");
    assert_eq!(a.diagnostics[0].span.start, src.find("false").unwrap());
}

#[test]
fn payload_requires_matching_true_edge() {
    let mut p = valid("fn f(x:int?)->int{return match x {Some(v)=>v,None=>1}}fn main(){}");
    let f = &mut p.functions[0];
    assert!(matches!(f.blocks[1].instructions[0].op, Op::Payload(0)));
    let Some(Exit::Branch(_, a, b)) = &mut f.blocks[0].exit else {
        panic!()
    };
    std::mem::swap(a, b);
    assert!(p.validate().is_err());
    let mut p = valid("fn main(){let a=Some(true)}");
    p.layouts[0].fields[0].offset = [0, 0];
    assert!(p.validate().is_err());
    let mut p = valid("fn main(){let a=Some(true)}");
    p.functions[0].locals[0] = Type::Int;
    assert!(p.validate().is_err());
}

#[test]
fn bounded_option_layout() {
    for n in 31..=33 {
        for ty in [
            format!("int{}", "?".repeat(n)),
            format!("{}int{}", "Option<".repeat(n), ">".repeat(n)),
        ] {
            let src = format!("fn main(){{let x:{ty}=None}}");
            let a = check("case", src.as_bytes());
            assert_eq!(
                a.diagnostics.first().map(|d| d.code),
                (n > 32).then_some("K0199")
            );
        }
    }
    assert_eq!(
        check("case", b"struct S{x:S?}fn main(){}").diagnostics[0].code,
        "K1101"
    );
}

#[test]
fn match_depth_recovery_and_option_word_limit() {
    for n in 126..=128 {
        let src = format!(
            "fn main(){{let x=Some(1)\nlet y={}0{}}}",
            "match x {Some(_)=>".repeat(n),
            ",None=>0}".repeat(n)
        );
        if n <= 127 {
            valid(&src);
        } else {
            assert_eq!(check("case", src.as_bytes()).diagnostics[0].code, "K0199");
        }
    }
    for tail in [
        "let a:Option<int",
        "match Some(1){Some(v)=>",
        "let a:Option<\n",
    ] {
        let src = format!("fn bad(){{{tail}\nfn good(){{}}");
        let a = check("case", src.as_bytes());
        assert!(!a.diagnostics.is_empty());
        assert_eq!(
            a.ast.nodes[*a.ast.roots.last().unwrap()].span.start,
            src.find("fn good").unwrap()
        );
    }
    for n in 62..=64 {
        let fields = |n| (0..n).map(|i| format!("x{i}:int,")).collect::<String>();
        let src = format!(
            "struct A{{{}}}struct B{{a:A,b:A,c:A,t:T}}struct T{{{}}}fn main(){{let y:B?=None}}",
            fields(64),
            fields(n)
        );
        let a = check("case", src.as_bytes());
        assert_eq!(
            a.diagnostics.first().map(|d| d.code),
            (n == 64).then_some("K0199")
        );
    }
}

#[test]
fn abandoned_operands_release_in_reverse_after_staging() {
    let p = valid(
        r#"struct S{a:str,b:str,c:int}
    fn f(x:int?)->str{
        let s=S(b:"b",a:"a",c:match x {Some(_)=>{return "out"},None=>{return "else"}})
    }
    fn main(){}"#,
    );
    let f = &p.functions[0];
    let plan = f.root_plan(&p.layouts).unwrap();
    for (block, roots) in f.blocks[1..].iter().zip(&plan[1..]) {
        assert!(matches!(block.instructions[0].op, Op::Str(_)));
        assert_eq!(roots.after, [vec![], vec![2], vec![1]]);
    }
}

#[test]
fn option_abi_budget_and_alias_checks() {
    for words in 255..=257 {
        let mut p = valid("fn f(x:unit?)->unit?{return x}fn main(){}");
        let f = &mut p.functions[0];
        f.locals.resize(words - 1, Type::Bool);
        f.arity = words - 1;
        if words <= 256 {
            p.validate().unwrap();
        } else {
            assert!(
                matches!(p.validate(),Err(kurumi_compiler::CompileError::Limit(s)) if s.starts_with("K1110"))
            );
        }
    }
    let mut p = valid("fn f(x:str?)->str?{return x}fn main(){var x=Some(\"x\")\nx=f(x)}");
    let call = p.functions[1].blocks[0]
        .instructions
        .iter_mut()
        .find(|i| matches!(i.op, Op::Call(..)))
        .unwrap();
    let Op::Call(_, args) = &call.op else {
        unreachable!()
    };
    call.dest = args[0];
    assert!(
        matches!(p.validate(),Err(kurumi_compiler::CompileError::Internal(s)) if s.contains("aliases"))
    );
}

fn errors(src: &str) -> Vec<(&'static str, &str)> {
    check("case", src.as_bytes())
        .diagnostics
        .iter()
        .map(|d| (d.code, &src[d.span.start..d.span.end]))
        .collect()
}

#[test]
fn returning_scrutinee_still_checks_patterns_and_arm_scopes() {
    let invalid = format!(
        "fn f(x:int?)->int{{match {RETURNS} {{Bad(v)=>missing(v),None=>()}}}}fn main(){{}}"
    );
    let diagnostics = errors(&invalid);
    assert_eq!(
        diagnostics.iter().map(|d| d.0).collect::<Vec<_>>(),
        ["K1105", "K1104", "K1105", "K1003"]
    );
    assert_eq!(diagnostics[3].1, "missing");
    let outer = format!("match {RETURNS} {{Some(y)=>print(y),Some(x)=>missing()}}");
    let src = format!("fn f(x:int?)->int{{{outer}\nreturn 2}}fn main(){{}}");
    assert_eq!(
        errors(&src),
        [
            ("K1105", outer.as_str()),
            ("K1104", RETURNS),
            ("K1105", "Some"),
            ("K1002", "x"),
            ("K1003", "missing"),
            ("K1010", "return 2"),
        ]
    );
    let src = format!(
        r#"fn f(x:int?)->int{{
        match {RETURNS} {{Some(y)=>print(y + "!"),None=>print(y)}}
    }}fn main(){{}}"#
    );
    assert_eq!(errors(&src), [("K1104", RETURNS), ("K1003", "y")]);
}

#[test]
fn returning_projection_propagates_through_mandatory_operands() {
    let src = format!("fn f(x:int?)->int{{let n=({RETURNS}).a.b*missing}}fn main(){{}}");
    assert_eq!(errors(&src), [("K1104", RETURNS), ("K1003", "missing")]);
    let src = format!(
        "fn f(x:int?)->int{{match ({RETURNS}).a {{Some(v)=>print(v),None=>print(())}}\nreturn 2}}fn main(){{}}"
    );
    assert_eq!(
        errors(&src),
        [("K1104", RETURNS), ("K1001", "()"), ("K1010", "return 2")]
    );
}

#[test]
fn unavailable_payload_is_not_definite_return() {
    for (input, code) in [("missing.field", "K1003"), ("42", "K1001")] {
        let src = format!(
            "fn f()->int{{match {input} {{Some(y)=>print(y.field),None=>unknown()}}}}fn main(){{}}"
        );
        assert_eq!(
            errors(&src),
            [
                ("K1009", "f"),
                (code, input.split('.').next().unwrap()),
                ("K1003", "unknown")
            ]
        );
    }
}
