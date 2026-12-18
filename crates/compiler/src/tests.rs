use super::*;

fn analyze(text: &str) -> Analysis<'_> {
    parse("test.krm", text.as_bytes())
}

fn valid(text: &str) -> Analysis<'_> {
    let a = analyze(text);
    assert!(a.diagnostics.is_empty(), "{text:?}: {:?}", a.diagnostics);
    a
}

#[test]
fn physical_lines_and_utf8() {
    let src = "// x\r\nfn f(\n) {\r\n\tprint(\"🦀\") // comment\n}";
    let a = valid(src);
    let lines: Vec<_> = a
        .tokens
        .iter()
        .filter(|t| t.kind == Kind::Nl)
        .map(|t| t.span)
        .collect();
    assert_eq!(
        lines,
        [
            Span { start: 4, end: 6 },
            Span { start: 11, end: 12 },
            Span { start: 15, end: 17 },
            Span { start: 42, end: 43 }
        ]
    );
    assert_eq!(a.location(src.find("\")").unwrap()), Some((4, 10)));
    assert_eq!(a.location(src.find('🦀').unwrap() + 1), None);
    assert_eq!(
        a.tokens.last().unwrap().span,
        Span {
            start: src.len(),
            end: src.len()
        }
    );
}

#[test]
fn invalid_input_locations() {
    for (bytes, offset) in [
        (&b"ab\xff"[..], 2),
        (&b"\xe2\x82"[..], 0),
        (&b"//\xc0\x80"[..], 2),
    ] {
        let a = parse("test", bytes);
        assert!(a.tokens.is_empty());
        assert_eq!(a.diagnostics[0].code, "K0001");
        assert_eq!(
            a.diagnostics[0].span,
            Span {
                start: offset,
                end: offset + 1
            }
        );
    }
    for (src, code, offset) in [
        ("//\0", "K0002", 2),
        ("fn f() {}\r", "K0002", 9),
        ("fn f(){g(\"bad\\q\")}", "K0003", 13),
        ("fn f(){g(\"bad\t\")}", "K0003", 13),
        ("fn f(){g(\"bad\n)}", "K0003", 9),
        ("fn f(){g(\"bad\\", "K0003", 9),
    ] {
        let a = analyze(src);
        let d = a.diagnostics.iter().find(|d| d.code == code).unwrap();
        assert_eq!(d.span.start, offset, "{src}");
    }
    valid(r#"fn f(){print("a\n\r\t\"\\// {b}")}"#);
}

#[test]
fn grammar_and_continuation_matrix() {
    for text in [
        "",
        "\n// eof",
        "fn first(){second()}fn second(){}",
        "fn f(\na:\ni64,\nb: bool\n) ->\nunit {\nvar x:\nint =\n0\nx +=\n- \n1\nx = 2\n}",
        "fn f() { let a = ( \n1 + // next\n\n2 \n) * 3\nreturn\nf(\na,\nb\n)\n}",
        "fn f() { if !\nfalse { f(\n) } else {return} }",
        "fn f(){let a: int = \"no types yet\"\nlet a = undefined}",
    ] {
        valid(text);
    }
    for op in [
        "+", "-", "*", "/", "%", "<", "<=", ">", ">=", "==", "!=", "||", "&&",
    ] {
        valid(&format!("fn f(){{return a {op}\nb}}"));
        for expr in [format!("a\n{op} b"), format!("(a\n{op} b)")] {
            assert!(
                !analyze(&format!("fn f(){{return {expr}}}"))
                    .diagnostics
                    .is_empty()
            );
        }
    }
    for text in [
        "fn f()\n{}",
        "fn f(a:int,){}",
        "fn f(a\n:int){}",
        "fn f(a:int\n,b:int){}",
        "fn f()\n-> int {}",
        "fn f(){f(a,)}",
        "fn f(){f(a\n,b)}",
        "fn f(){return f\n(a)}",
        "fn f(){return (f\n(a))}",
        "fn f(){return (,)}",
        "fn f(){let x\n= 0}",
        "fn f(){x\n+= 1}",
        "fn f(){if true\n{}}",
        "fn f(){if true {}\nelse {}}",
        "fn f(){if true {} else\n{}}",
        "fn f(){f() f()}",
        "fn f(){f();}",
        "fn f(){return 1 < 2 == 3}",
        "fn f(){return 1abc}",
        "fn f(){let x: 1 = 1}",
        "fn f(){return\n-1}",
    ] {
        assert!(!analyze(text).diagnostics.is_empty(), "{text:?}");
    }
    let a = analyze("fn f(){return\n-1}");
    assert!(
        a.ast
            .nodes
            .iter()
            .any(|n| matches!(n.syntax, Syntax::Return(None)))
    );
}

#[test]
fn lossless_integer_and_grouping() {
    for digits in [
        "00042",
        "9223372036854775808",
        "99999999999999999999999999",
        &"9".repeat(100_000),
    ] {
        let src = format!("fn f(){{return -(({digits}))}}");
        let a = valid(&src);
        let n = &a.ast.nodes;
        assert!(matches!(n[0].syntax, Syntax::Integer));
        assert_eq!(
            n[0].span,
            Span {
                start: 17,
                end: 17 + digits.len()
            }
        );
        assert_eq!(&src[n[0].span.start..n[0].span.end], digits);
        assert!(matches!(n[1].syntax, Syntax::Group(0)));
        assert!(matches!(n[2].syntax, Syntax::Group(1)));
        assert!(matches!(n[3].syntax, Syntax::Unary { operand: 2, .. }));
    }
}

#[test]
fn precedence_and_associativity() {
    let a = valid("fn f(){return 9-2-3*4==5||true&&false}");
    let ops: Vec<_> = a
        .ast
        .nodes
        .iter()
        .filter_map(|n| match n.syntax {
            Syntax::Binary { left, op, right } => Some((left, op.kind, right)),
            _ => None,
        })
        .collect();
    assert_eq!(
        ops,
        [
            (0, Kind::Minus, 1),
            (3, Kind::Star, 4),
            (2, Kind::Minus, 5),
            (6, Kind::Eq, 7),
            (9, Kind::And, 10),
            (8, Kind::Or, 11)
        ]
    );
    assert_eq!(a.ast.nodes[6].span, Span { start: 14, end: 21 });
}

#[test]
fn delimiter_lookahead_preserves_next_statement() {
    for broken in [
        "f(",
        "f(a,",
        "f(a",
        "let x = (",
        "return ((a",
        "f(a +",
        "f(!",
    ] {
        for next in [
            "let y = 2",
            "var y = 2",
            "if true {}",
            "return",
            "y = 2",
            "y += 2",
        ] {
            let src = format!("fn f(){{{broken} // end\r\n\n{next}\n}}");
            let a = analyze(&src);
            let d = a.diagnostics.iter().find(|d| d.code == "K0102").unwrap();
            let stop = src.find('\r').unwrap();
            assert_eq!(
                d.related.unwrap().0,
                Span {
                    start: stop,
                    end: stop + 2
                },
                "{src}"
            );
            assert!(
                a.ast
                    .nodes
                    .iter()
                    .any(|n| &src[n.span.start..n.span.end] == next),
                "{src}"
            );
        }
    }
}

#[test]
fn malformed_declarations_preserve_following_function() {
    for prefix in [
        "fn f(){f(a\n}",
        "fn f(){ if true {",
        "fn f(a: int",
        "fn f(){return (1",
        "fn f(){g(\"\\q\")}",
        "fn f(){return f(\n",
        "fn bad() {return )\n}",
        ") } )",
        "fn fn",
        "fn f(){f(a,\n}",
    ] {
        let suffix = "fn good(){\nlet a = 1\nlet b = 2\n}";
        let src = format!("{prefix}\n{suffix}");
        let a = analyze(&src);
        assert!(!a.diagnostics.is_empty());
        let root = &a.ast.nodes[*a.ast.roots.last().unwrap()];
        assert!(matches!(root.syntax, Syntax::Function { .. }), "{src}");
        assert_eq!(&src[root.span.start..root.span.end], suffix);
        assert!(a.diagnostics.iter().all(|d| d.span.start <= prefix.len()));
    }
    let a = analyze("fn bad(){g(1\n}");
    assert_eq!(a.diagnostics.len(), 1);
    assert_eq!(a.diagnostics[0].span, Span { start: 10, end: 11 });
    assert_eq!(
        a.diagnostics[0].related.unwrap().0,
        Span { start: 12, end: 13 }
    );
    let a = analyze(") } ) fn good(){}");
    assert_eq!(a.diagnostics.len(), 1);
    assert_eq!(a.diagnostics[0].code, "K0101");
}

fn limit(a: &Analysis<'_>) -> bool {
    a.diagnostics.last().is_some_and(|d| d.code == "K0199")
}

#[test]
fn file_and_token_limits() {
    for len in [MAX_BYTES - 1, MAX_BYTES, MAX_BYTES + 1] {
        let mut bytes = vec![b' '; len];
        if len > MAX_BYTES {
            bytes[0] = 0xff;
        }
        let a = parse("test", &bytes);
        assert_eq!(limit(&a), len > MAX_BYTES);
        if len > MAX_BYTES {
            assert_eq!(a.diagnostics[0].span, Span::default());
        } else {
            assert!(a.diagnostics.is_empty());
        }
    }
    for n in [249_999, 250_000, 250_001] {
        let s = "\r\n".repeat(n);
        let a = analyze(&s);
        assert_eq!(limit(&a), n > 250_000);
        if n > 250_000 {
            assert_eq!(a.diagnostics[0].span.start, 500_000);
            assert!(a.ast.nodes.is_empty());
        } else {
            assert_eq!(a.tokens.len(), n + 1);
        }
    }
}

#[test]
fn syntax_depth_matrix() {
    for total in 127..=129 {
        let n = total - 1; // The function body is the first block.
        for expr in [
            format!("{}1{}", "(".repeat(n), ")".repeat(n)),
            format!("{}1{}", "f(".repeat(n), ")".repeat(n)),
            format!("{}1", "-".repeat(n)),
            format!("1{}", "+1".repeat(n)),
            format!("{}1{}", "!".repeat(n / 2), "+1".repeat(n - n / 2)),
        ] {
            let src = format!("fn f(){{return {expr}}}");
            let a = analyze(&src);
            assert_eq!(limit(&a), total > 128, "{src}");
            assert_eq!(a.diagnostics.len(), usize::from(total > 128));
        }
        let src = format!(
            "fn f(){{{}return {}true{}}}",
            "if true {".repeat(n / 2),
            "!".repeat(n % 2),
            "}".repeat(n / 2)
        );
        let a = analyze(&src);
        assert_eq!(limit(&a), total > 128);
        assert_eq!(a.diagnostics.len(), usize::from(total > 128));
    }
}

#[test]
fn recovery_limits() {
    for n in [63, 64, 65] {
        let src = format!("{}fn ok(){{}}", ")".repeat(n));
        let a = analyze(&src);
        assert_eq!(limit(&a), n > 64);
        if n > 64 {
            assert_eq!(a.diagnostics.last().unwrap().span.start, 64);
        }
    }
    for n in [2047, 2048, 2049] {
        let mut src = "fn f(){\n".to_string();
        for chunk in vec![')'; n].chunks(64) {
            src.extend(chunk);
            src.push('\n');
        }
        src.push('}');
        let a = analyze(&src);
        assert_eq!(limit(&a), n > 2048);
        if n > 2048 {
            assert_eq!(
                a.diagnostics.last().unwrap().message,
                "file recovery limit exceeded"
            );
        }
    }
}

#[test]
fn diagnostic_cap_and_sorting() {
    for n in [99, 100, 101] {
        for src in ["@".repeat(n), format!("fn f(){{\n{}}}", ")\n".repeat(n))] {
            let a = analyze(&src);
            assert_eq!(a.diagnostics.len(), n.min(100));
            assert_eq!(limit(&a), n > 100);
            assert!(a.diagnostics[..n.min(99)].iter().all(|d| d.code != "K0199"));
        }
    }
    let a = analyze(") @");
    assert_eq!(a.diagnostics[0].code, "K0101");
    assert_eq!(a.diagnostics[1].code, "K0002");
}

#[test]
fn rendered_width_escape_and_columns() {
    for n in [119, 120, 121, 500] {
        let src = format!("{}@", " ".repeat(n - 1));
        let a = analyze(&src);
        let rendered = a.render(&a.diagnostics[0]);
        let line = rendered
            .lines()
            .nth(2)
            .unwrap()
            .strip_prefix(" 1 | ")
            .unwrap();
        assert_eq!(line.chars().count(), n.min(120));
        assert_eq!(line.starts_with("..."), n > 120);
        assert!(line.ends_with('@'));
        assert_eq!(
            rendered.lines().nth(3).unwrap().find('^'),
            Some(n.min(120) + 4)
        );
    }
    let a = parse(
        "\x1b\u{202e}",
        "\t// x\n\t@ // 🦀\x1b\u{2066}\u{7f}".as_bytes(),
    );
    let out = a.render(&a.diagnostics[0]);
    assert!(out.contains(":2:2\n 2 |     @"));
    assert!(out.contains(r"\u{1b}\u{2066}\u{7f}"));
    assert!(!out.contains(['\x1b', '\u{202e}', '\u{2066}']));
}

#[test]
fn deterministic_malformed_corpus() {
    let mut state = 0x5eed_u32;
    let mut next = || {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        state as usize
    };
    let seed = b"fn f(a:int){if a>1{return f(a-1)}else{return 0}}\nfn g(){}";
    let alphabet = b"fn let var if }{,()/!+=\"\r\n\t12349_\0;?\\";
    for case in 0..4096 {
        let mut bytes = seed.to_vec();
        for _ in 0..(1 + next() % 64) {
            let index = next() % bytes.len();
            bytes[index] = if case % 3 == 0 {
                next() as u8
            } else {
                alphabet[next() % alphabet.len()]
            };
        }
        let a = parse("seed", &bytes);
        let b = parse("seed", &bytes);
        assert_eq!(a.ast, b.ast);
        assert_eq!(a.diagnostics, b.diagnostics);
        assert!(a.diagnostics.len() <= 100);
        for d in &a.diagnostics {
            assert!(d.span.start <= d.span.end && d.span.end <= bytes.len());
            assert!(!a.render(d).is_empty());
        }
    }
}

#[test]
fn error_locations_after_many_lines_and_wide_scalars() {
    let src = format!("{}fn f() {{print(\"🦀\") @}}", "\n".repeat(11));
    let a = analyze(&src);
    let output = a.render(&a.diagnostics[0]);
    assert!(output.contains("test.krm:12:20"));
    let mut lines = output.lines().skip(2);
    let excerpt = lines.next().unwrap();
    let underline = lines.next().unwrap();
    assert_eq!(
        excerpt.split('@').next().unwrap().chars().count(),
        underline.find('^').unwrap()
    );
}

#[test]
fn continuation_cannot_swallow_assignment_or_binding() {
    for broken in ["let x:", "let x =", "x +=", "return 1 +"] {
        let src = format!("fn f(){{{broken}\nlet y = 1\n}}");
        let a = analyze(&src);
        assert_eq!(a.diagnostics[0].span.start, src.find('\n').unwrap());
        assert!(
            a.ast
                .nodes
                .iter()
                .any(|n| matches!(n.syntax, Syntax::Binding { .. })
                    && &src[n.span.start..n.span.end] == "let y = 1")
        );
    }
}

#[test]
fn truncated_excerpt_keeps_focus_and_correct_width() {
    for offset in [0, 50, 119, 120, 121, 360] {
        let src = format!("{}@{}", " ".repeat(offset), " ".repeat(360));
        let a = analyze(&src);
        let rendered = a.render(&a.diagnostics[0]);
        let line = rendered.lines().nth(2).unwrap();
        let marker = rendered.lines().nth(3).unwrap();
        assert_eq!(line.chars().count(), 125);
        assert_eq!(line.find('@'), marker.find('^'));
        assert!(line.ends_with("..."));
    }
}

#[test]
fn limit_takes_last_slot_even_after_a_hundred_errors() {
    let src = format!("{}{}", "@".repeat(100), "\n".repeat(250_001));
    let a = analyze(&src);
    assert_eq!(a.diagnostics.len(), 100);
    assert_eq!(a.diagnostics[98].span.start, 98);
    assert_eq!(a.diagnostics[99].code, "K0199");
    assert_eq!(a.diagnostics[99].span.start, 250_100);
}

#[test]
fn regression_early_lexer_stop_preserves_physical_line() {
    for nl in ["\n", "\r\n"] {
        let first = "@".repeat(101);
        let src = format!("{first}{nl}fn second_line() {{}}{nl}");
        let a = analyze(&src);
        assert!(limit(&a));
        for d in &a.diagnostics {
            let rendered = a.render(d);
            assert_eq!(rendered.lines().nth(2).unwrap(), format!(" 1 | {first}"));
        }
        let src = format!("{}let a = 1{nl}let b = 2{nl}", "\n".repeat(250_000));
        let a = analyze(&src);
        assert!(limit(&a));
        assert_eq!(
            a.render(&a.diagnostics[0]).lines().nth(2),
            Some(" 250001 | let a = 1")
        );

        let src = format!("{}{}@{nl}hidden", "🦀".repeat(100), " ".repeat(80));
        let a = analyze(&src);
        let rendered = a.render(a.diagnostics.last().unwrap());
        let excerpt = rendered
            .lines()
            .nth(2)
            .unwrap()
            .strip_prefix(" 1 | ")
            .unwrap();
        assert_eq!(excerpt.chars().count(), 120);
        assert!(excerpt.ends_with('@'));
    }
}

#[test]
fn regression_bom_stops_before_lexing() {
    let a = analyze("\u{feff}fn f() {}");
    assert_eq!(a.diagnostics.len(), 1);
    assert_eq!(a.diagnostics[0].code, "K0001");
    assert_eq!(a.diagnostics[0].span, Span { start: 0, end: 3 });
    assert!(a.tokens.is_empty() && a.ast.nodes.is_empty());
    valid("fn f() {print(\"İstanbul 🦀\")}");
}

#[test]
fn regression_arrow_preserves_synchronization_newline() {
    let src = "fn broken() ->\nfn good() {}";
    let a = analyze(src);
    assert_eq!(a.diagnostics.len(), 1);
    assert_eq!(a.diagnostics[0].code, "K0101");
    assert_eq!(a.diagnostics[0].span, Span { start: 14, end: 15 });
    let last = &a.ast.nodes[*a.ast.roots.last().unwrap()];
    assert!(matches!(last.syntax, Syntax::Function { .. }));
    assert_eq!(&src[last.span.start..last.span.end], "fn good() {}");
    valid("fn good() ->\nint {return 1}");
}

#[test]
fn regression_fatal_skip_limit_allocates_no_error_node() {
    let src = ")".repeat(65);
    let a = analyze(&src);
    assert!(limit(&a));
    assert!(a.ast.nodes.is_empty());
}
