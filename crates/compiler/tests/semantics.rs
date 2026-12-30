use kurumi_compiler::{Analysis, Span, Symbol, Syntax, Type, check, parse};

fn inspect(src: &str) -> Analysis<'_> {
    check("test.krm", src.as_bytes())
}

fn valid(src: &str) -> Analysis<'_> {
    let a = inspect(src);
    assert!(a.diagnostics.is_empty(), "{:?}", a.diagnostics);
    assert!(a.semantics.is_some());
    a
}

fn error(src: &str, code: &str, label: &str) {
    let a = inspect(src);
    assert_eq!(a.diagnostics.len(), 1, "{src}: {:?}", a.diagnostics);
    let d = &a.diagnostics[0];
    assert_eq!(d.code, code, "{src}");
    assert_eq!(&src[d.span.start..d.span.end], label, "{src}");
}

#[test]
fn syntax_errors_skip_semantics() {
    for src in [
        "fn bad( {",
        "fn f(){let x = ?}",
        "fn main(){return (1}",
        "fn x(){return @}",
    ] {
        let a = inspect(src);
        assert_eq!(a.diagnostics, parse("test.krm", src.as_bytes()).diagnostics);
        assert!(a.semantics.is_none());
    }
    assert!(
        parse("test.krm", b"fn main(){let age:int=\"18\"}")
            .diagnostics
            .is_empty()
    );
}

#[test]
fn executable_entry() {
    valid("fn main()->unit {}");
    error("", "K1008", "");
    error("fn f(){}", "K1008", "");
    error("fn main(x:int) {}", "K1008", "main");
    error("fn main()->int {return 0}", "K1008", "main");
    error("fn main(){}fn main(){}", "K1002", "main");
}

#[test]
fn all_signatures_precede_bodies() {
    valid(
        "fn main(){let answer = even(10)}
    fn even(n:int)->bool { if n == 0 {return true} else {return odd(n-1)} }
    fn odd(n:i64)->bool { if n == 0 {return false} else {return even(n-1)} }",
    );
    valid("fn main(){main()}");
    error("fn main(){f()}fn f(){}fn f(){}", "K1002", "f");
    error("fn main(){let f=1}fn f(){}", "K1002", "f");
    error("fn main(){}fn f(main:int){}", "K1002", "main");
}

#[test]
fn block_visibility_and_duplicate_labels() {
    valid("fn main(){if true {let x=1} else {let x=false}\nlet x=\"ok\"\nprint(x)}");
    for (src, code, name) in [
        ("fn main(){let x=x}", "K1003", "x"),
        ("fn main(){if true {let x=1}\nlet y=x}", "K1003", "x"),
        (
            "fn main(){if true {let s=\"a\"} else {print(s)}}",
            "K1003",
            "s",
        ),
        ("fn main(){let x=1\nif true {let x=2}}", "K1002", "x"),
        ("fn f(x:int,x:str){}fn main(){}", "K1002", "x"),
        ("fn f(x:int){let x=2}fn main(){}", "K1002", "x"),
        ("fn main(){let print=42}", "K1002", "print"),
        ("fn print(){}fn main(){}", "K1002", "print"),
        ("fn f(print:int){}fn main(){}", "K1002", "print"),
        ("fn main(){x=1}", "K1003", "x"),
        ("fn main(){missing()}", "K1003", "missing"),
        ("fn f(x:int){}fn main(){let y=x}", "K1003", "x"),
    ] {
        error(src, code, name);
    }
    let src = "fn main(){let count=0\nlet count=1}";
    let a = inspect(src);
    let d = &a.diagnostics[0];
    assert_eq!(d.span.start, src.rfind("count").unwrap());
    assert_eq!(d.related.unwrap().0.start, src.find("count").unwrap());
}

#[test]
fn inferred_types_and_stable_resolution() {
    let src = "fn main(){var n:i64=0\nn+=1\nlet flag=n>=1 && !false\nlet msg=\"text\"\nlet done=print(msg)}";
    let a = valid(src);
    let facts = a.semantics.unwrap();
    let mut bindings = Vec::new();
    for (id, node) in a.ast.nodes.iter().enumerate() {
        match &node.syntax {
            Syntax::Binding { .. } => bindings.push(id),
            Syntax::Assignment { .. } => assert_eq!(
                facts.resolutions[id],
                Some(Symbol::Declaration(bindings[0]))
            ),
            Syntax::Name => {
                let decl = if &src[node.span.start..node.span.end] == "n" {
                    bindings[0]
                } else {
                    bindings[2]
                };
                assert_eq!(facts.resolutions[id], Some(Symbol::Declaration(decl)));
            }
            Syntax::Call { .. } => assert_eq!(facts.resolutions[id], Some(Symbol::Print)),
            _ => {}
        }
    }
    assert_eq!(
        bindings
            .iter()
            .map(|&id| facts.types[id].unwrap())
            .collect::<Vec<_>>(),
        [Type::Int, Type::Bool, Type::Str, Type::Unit]
    );
    assert_eq!(Some(facts), inspect(src).semantics);
}

#[test]
fn mutable_assignment_requires_canonical_type() {
    valid("fn set(n:i64)->int{var i:int=n\ni+=n\ni=n\nreturn i}fn main(){var b=true\nb=false}");
    for (src, code, label) in [
        ("let n=1\nn=2", "K1005", "n"),
        ("let n=1\nn+=2", "K1005", "n"),
        ("var n=1\nn+=false", "K1001", "false"),
        ("var b=true\nb+=1", "K1001", "b"),
        ("var s=\"x\"\ns=0", "K1001", "0"),
        ("let x:int=\"18\"", "K1001", "\"18\""),
        ("main=1", "K1004", "main"),
    ] {
        error(&format!("fn main(){{{src}}}"), code, label);
    }
    error("fn f(n:int){n=1}fn main(){}", "K1005", "n");
    let a = inspect("fn main(){var s=\"a\"\ns+=\"b\"}");
    assert_eq!(
        a.diagnostics.iter().map(|d| d.code).collect::<Vec<_>>(),
        ["K1001", "K1001"]
    );
}

#[test]
fn calls_and_prelude() {
    valid("fn f(s:str,b:bool,n:int){print(s)\nprint(b)\nprint(n)}fn main(){f(\"yes\",true,1)}");
    valid(
        "fn main(){let a=str(1)\nlet b=str(true)\nlet c=str(\"ok\")\nlet d:Result<int,ParseError>=int(\"42\")\nlet e=format(\"{} {}\",a,42)}",
    );
    for (body, code, label) in [
        ("print()", "K1006", "print"),
        ("print(())", "K1001", "()"),
        ("print(\"x\",\"y\")", "K1006", "print"),
        ("let s=str(())", "K1001", "()"),
        ("let n=int(42)", "K1001", "42"),
        ("let r=format()", "K1006", "format"),
        ("let t=\"x\"\nlet r=format(t)", "K1001", "t"),
        ("let r=format(\"{}\")", "K1006", "format"),
        ("let r=format(\"{}\", 1, 2)", "K1006", "format"),
        ("let r=format(\"{x}\", 1)", "K1001", "\"{x}\""),
        ("let r=format(\"{\")", "K1001", "\"{\""),
        ("let r=format(\"}\")", "K1001", "\"}\""),
        ("let r=format(\"{}\", ())", "K1001", "()"),
        ("let r=f\"val: {()}\"", "K1001", "()"),
        ("let r=f\"bad: {unknown}\"", "K1003", "unknown"),
        ("break", "K1011", "break"),
        ("continue", "K1011", "continue"),
        ("while 1 {}", "K1001", "1"),
        ("for i in \"a\"..5 {}", "K1001", "\"a\""),
        ("for i in 0..5 { i = 2 }", "K1005", "i"),
        ("let x=print", "K1004", "print"),
        ("let x=1\nx()", "K1004", "x"),
        // Note: `let x = f` became valid in P1 (first-class function values); `let x = print` still fails with K1004.
        ("let x=f()", "K1006", "f"),
        ("let x=f(1,false)", "K1001", "false"),
        ("f(1,\"y\")", "K1001", "f(1,\"y\")"),
    ] {
        error(
            &format!("fn main(){{{body}}}fn f(a:int,b:str)->int{{return a}}"),
            code,
            label,
        );
    }
}

#[test]
fn return_paths() {
    valid(
        "fn f(b:bool)->str { if b {return \"a\"} else {if !b {return \"b\"} else {return \"c\"}} }fn main(){return print(f(true))}",
    );
    valid("fn f(b:bool)->int {if b {return 1}\nreturn 2}fn main(){return}");
    for (src, code, label) in [
        ("fn f()->int {}", "K1009", "f"),
        ("fn f()->int {if true {return 1}}", "K1009", "f"),
        ("fn f()->bool {return 1}", "K1001", "1"),
        ("fn f()->str {return}", "K1001", "return"),
        ("fn f(){return 2}", "K1001", "2"),
        ("fn f(){return\nprint(\"no\")}", "K1010", "print(\"no\")"),
        (
            "fn f(){if true {return} else {return}\nreturn}",
            "K1010",
            "return",
        ),
        ("fn f(){if 1 {}}", "K1001", "1"),
    ] {
        error(&format!("{src}fn main(){{}}"), code, label);
    }
}

#[test]
fn operators() {
    for op in ["+", "-", "*", "/", "%", "<", "<=", ">", ">="] {
        let ty = if matches!(op, "+" | "-" | "*" | "/" | "%") {
            "int"
        } else {
            "bool"
        };
        valid(&format!("fn main(){{let a:{ty}=1 {op} 2}}"));
        error(&format!("fn main(){{let a=true {op} 2}}"), "K1001", "true");
    }
    valid("fn main(){let b:bool=1!=2 && true==false || \"x\"==\"x\"\nlet x=false && (1/0==0)}");
    for (expr, label) in [
        ("!1", "1"),
        ("-true", "true"),
        ("true || 2", "2"),
        ("1 && false", "1"),
        ("1 == true", "true"),
    ] {
        error(&format!("fn main(){{let x={expr}}}"), "K1001", label);
    }
    error("fn main(){let x=main()==main()}", "K1011", "==");
}

#[test]
fn checked_decimal_magnitude_only_crosses_groups() {
    for expr in [
        "9223372036854775807",
        "-9223372036854775808",
        "-(9223372036854775808)",
        "-((0009223372036854775808))",
        "--9223372036854775808",
        "-(-9223372036854775808)",
        "9223372036854775807+1",
    ] {
        valid(&format!("fn main(){{let n:int={expr}}}"));
    }
    for (expr, label) in [
        ("9223372036854775808", "9223372036854775808"),
        ("((9223372036854775808))", "9223372036854775808"),
        ("-9223372036854775809", "9223372036854775809"),
        ("-(9223372036854775808+0)", "9223372036854775808"),
        ("-id(9223372036854775808)", "9223372036854775808"),
    ] {
        error(
            &format!("fn id(x:int)->int{{return x}}fn main(){{let n={expr}}}"),
            "K1007",
            label,
        );
    }
    let prefix = "fn main(){let n=";
    let len = kurumi_compiler::MAX_BYTES - prefix.len() - 1;
    let huge = "9".repeat(len);
    error(&format!("{prefix}{huge}}}"), "K1007", &huge);
    valid(&format!("{prefix}{}}}", "0".repeat(len)));
}

#[test]
fn diagnostics_are_bounded_and_ordered() {
    for count in [99, 100, 101, 10_000] {
        let src = format!("fn main(){{{}}}", "missing()\n".repeat(count));
        let a = inspect(&src);
        assert_eq!(a.diagnostics, inspect(&src).diagnostics);
        assert_eq!(a.diagnostics.len(), count.min(100));
        assert_eq!(
            a.diagnostics.last().unwrap().code,
            if count > 100 { "K0199" } else { "K1003" }
        );
        assert_eq!(
            a.diagnostics[98].span,
            Span {
                start: 990,
                end: 997
            }
        );
    }
    let src = "fn main(){print(())}fn a(){}fn a(){}";
    let a = inspect(src);
    assert_eq!(a.diagnostics[0].code, "K1001");
    assert_eq!(a.diagnostics[1].code, "K1002");
    assert_eq!(
        a.render(&a.diagnostics[0]),
        "error[K1001]: expected str, int, f64, or bool, found unit\n --> test.krm:1:17\n 1 | fn main(){print(())}fn a(){}fn a(){}\n   |                 ^^\n"
    );
}

#[test]
fn depth_and_linear_scope_storage() {
    for n in [126, 127, 128] {
        let src = format!("fn main(){{let x={}1{}}}", "(".repeat(n), ")".repeat(n));
        let a = inspect(&src);
        assert_eq!(a.semantics.is_some(), n <= 127);
        if n > 127 {
            assert_eq!(a.diagnostics[0].code, "K0199");
        } else {
            assert!(a.diagnostics.is_empty());
        }
    }
    let mut src = String::from("fn main(){");
    for i in 0..40_000 {
        src.push_str(&format!("let n{i}=1\n"));
    }
    src.push_str("let z=n39999+n0}");
    let a = valid(&src);
    let facts = a.semantics.unwrap();
    assert_eq!(facts.types.len(), a.ast.nodes.len());
    assert_eq!(facts.resolutions.len(), a.ast.nodes.len());
}

#[test]
fn bounded_calls_do_not_expand_the_call_graph() {
    let mut src = String::from("fn main(){f0()}");
    for i in 0..10_000 {
        src.push_str(&format!("fn f{i}(){{f{}()}}", (i + 1) % 10_000));
    }
    valid(&src);
    for depth in [126, 127, 128] {
        let src = format!(
            "fn id(x:int)->int{{return x}}fn main(){{let a={}1{}}}",
            "id(".repeat(depth),
            ")".repeat(depth)
        );
        let a = inspect(&src);
        if depth <= 127 {
            assert!(a.diagnostics.is_empty());
            let facts = a.semantics.unwrap();
            let id = a.ast.roots[0];
            assert_eq!(
                facts
                    .resolutions
                    .iter()
                    .filter(|&&target| target == Some(Symbol::Declaration(id)))
                    .count(),
                depth + 1
            );
        } else {
            assert!(a.semantics.is_none());
            assert_eq!(a.diagnostics[0].code, "K0199");
        }
    }
}

#[test]
fn unresolved_types_do_not_conceal_independent_errors() {
    let src =
        "fn main(){let value=missing\nunknown(value,other)\nif true {let value=2}\nprint(value)}";
    let a = inspect(src);
    let errors: Vec<_> = a
        .diagnostics
        .iter()
        .map(|d| (d.code, &src[d.span.start..d.span.end]))
        .collect();
    assert_eq!(
        errors,
        [
            ("K1003", "missing"),
            ("K1003", "unknown"),
            ("K1003", "other"),
            ("K1002", "value")
        ]
    );
}

#[test]
fn exact_token_ceiling_applies_before_semantic_analysis() {
    for count in [249_999, 250_000, 250_001] {
        let src = format!("fn main(){{}}{}", "\n".repeat(count - 6));
        let a = inspect(&src);
        if count <= 250_000 {
            assert!(a.semantics.is_some());
            assert!(a.diagnostics.is_empty());
        } else {
            assert!(a.semantics.is_none());
            assert_eq!(a.diagnostics[0].code, "K0199");
        }
    }
}

#[test]
fn concatenation_requires_two_strings() {
    valid(r#"fn main(){let x:str = "a" + "b" + "c"}"#);
    error(r#"fn main(){let x = "a" + 1}"#, "K1001", "1");
    error(r#"fn main(){let x = 1 + "a"}"#, "K1001", r#""a""#);
}
