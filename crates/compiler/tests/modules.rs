use kurumi_compiler::{MAX_BYTES, check_project, mir};
use std::{collections::BTreeMap, io};

fn graph(entry: &str, files: &[(&str, &str)]) -> Vec<String> {
    let mut text = String::new();
    let mut reads = BTreeMap::new();
    let a = check_project("main.krm", &mut text, |path, _| {
        assert!(
            reads.insert(path.to_owned(), ()).is_none(),
            "duplicate read {path}"
        );
        if path == "main.krm" {
            return Ok(entry.as_bytes().to_vec());
        }
        files
            .iter()
            .find(|f| f.0 == path)
            .map(|f| f.1.as_bytes().to_vec())
            .ok_or(io::ErrorKind::NotFound.into())
    })
    .unwrap();
    if a.diagnostics.is_empty() {
        mir::lower(&a).unwrap();
    }
    a.diagnostics.iter().map(|d| a.render(d)).collect()
}

#[test]
fn diamond_imports_bind_original_declarations() {
    let files = [
        (
            "a.krm",
            "import types.S as A\npub fn make()->Result<A?,int>{return Ok(Some(A()))}",
        ),
        (
            "b.krm",
            "import types.S as B\npub fn use_it(x:Result<Option<B>,i64>){}",
        ),
        ("types.krm", "pub struct S{}"),
    ];
    let entry = "import a.make\nimport b.use_it as consume\nfn main(){consume(make())}";
    assert_eq!(graph(entry, &files), Vec::<String>::new());
    let duplicate = graph(
        "import a.make\nimport a.make as second\nfn main(){}",
        &files,
    );
    assert_eq!(duplicate.len(), 1);
    assert!(
        duplicate[0].contains("K1107")
            && duplicate[0].contains("main.krm:2:1")
            && duplicate[0].contains("first imported at main.krm:1:1")
    );
    let distinct = graph(
        "import a.make\nimport other.S\nfn main(){let x:Result<S?,int>=make()}",
        &[files[0], files[2], ("other.krm", "pub struct S{}")],
    );
    assert!(distinct[0].contains("K1001"), "{distinct:?}");
}

#[test]
fn visibility_and_entry() {
    for (source, body, code) in [
        ("fn f(){}", "", "K1109"),
        (
            "struct Hidden{} pub fn f(x:Result<int,Option<Hidden>>){}",
            "",
            "K1109",
        ),
        (
            "struct H{} pub struct S{pub x:H?} pub fn f(v:S){}",
            "",
            "K1109",
        ),
        (
            "pub struct S{x:int} pub fn f()->S{return S(x:0)}",
            "let y=f().x",
            "K1109",
        ),
        ("pub fn f(){} fn main(){}", "", "K1008"),
        ("pub fn f(){}", "let f=1", "K1002"),
    ] {
        let d = graph(
            &format!("import m.f\nfn main(){{{body}}}"),
            &[("m.krm", source)],
        );
        assert!(d.iter().any(|s| s.contains(code)), "{source}: {d:?}");
    }
    let d = graph(
        "import m.S\nfn main(){let x=S(h:1)}",
        &[("m.krm", "pub struct S{h:int}")],
    );
    assert!(d[0].contains("K1109"));
    let d = graph(
        "import m.f\nfn main(){}",
        &[("m.krm", "import lib.f"), ("lib.krm", "pub fn f(){}")],
    );
    assert!(d[0].contains("K1107"));
    let d = graph(
        "import m.f\nfn main(){}",
        &[(
            "m.krm",
            "struct H{} pub struct S{h:H} pub fn f()->S{return S(h:H())}",
        )],
    );
    assert!(d.is_empty(), "{d:?}");
}

#[test]
fn cycles_missing_and_collision() {
    let d = graph(
        "import a.f\nfn main(){}",
        &[("a.krm", "import b.g"), ("b.krm", "import a.f")],
    );
    assert!(d[0].contains("K1108") && d[0].contains("a.krm -> b.krm -> a.krm"));
    let d = graph(
        "import a.f\nfn main(){}",
        &[("a.krm", "\nimport missing.g")],
    );
    assert!(
        d[0].contains("K1107") && d[0].contains("a.krm:2:1"),
        "{d:?}"
    );
    for name in ["print", "main", "Option"] {
        let d = graph(
            &format!("import a.f as {name}\nfn main(){{}}"),
            &[("a.krm", "pub fn f(){}")],
        );
        assert!(d[0].contains(if name == "Option" { "K1100" } else { "K1107" }));
    }
}

#[test]
fn discovery_and_report_limits() {
    for n in [99, 100, 101] {
        let z = format!("import a.h\n{}", "@".repeat(n - 2));
        let d = graph(
            "import z.f\nimport zz.g\nfn main(){}",
            &[
                ("z.krm", "import a.h\npub fn f(){}"),
                ("a.krm", "@@"),
                ("zz.krm", &z),
            ],
        );
        assert_eq!(d.len(), n.min(100));
        assert!(d[0].contains("a.krm:1:1"));
        assert_eq!(d.last().unwrap().contains("K0199"), n == 101);
        if n == 101 {
            assert!(d.last().unwrap().contains("zz.krm:2:99"));
        }
    }
    let d = graph(
        "import z.f\nimport zz.g\nfn main(){}",
        &[("z.krm", "@@"), ("zz.krm", &"\n".repeat(250_001))],
    );
    assert_eq!(d.len(), 3);
    assert!(d[2].contains("K0199") && d[2].contains("zz.krm:250001:1"));
}

#[test]
fn graph_file_and_edge_limits() {
    for (cap, files) in [(128, true), (1024, false)] {
        for n in [cap - 1, cap, cap + 1] {
            let mut entry = String::new();
            let mut lib = String::new();
            for i in 0..if files { n - 1 } else { n } {
                entry.push_str(&format!("import m{}.f{i}\n", if files { i } else { 0 }));
                if !files {
                    lib.push_str(&format!("pub fn f{i}(){{}}\n"));
                }
            }
            entry.push_str("fn main(){}");
            let a = check_project("e.krm", &mut String::new(), |path, _| {
                Ok(if path == "e.krm" {
                    entry.clone()
                } else if files {
                    format!("pub fn f{}(){{}}", &path[1..path.len() - 4])
                } else {
                    lib.clone()
                }
                .into_bytes())
            })
            .unwrap()
            .diagnostics;
            assert_eq!(a.len(), usize::from(n > cap), "{a:?}");
            if n > cap {
                assert_eq!(a[0].code, "K0199");
            }
        }
    }
}

#[test]
fn global_source_and_token_limits() {
    for bytes in [true, false] {
        for delta in [-1isize, 0, 1] {
            let mut buf = String::new();
            let mut remaining = if bytes { 4 * MAX_BYTES } else { 1_000_000 };
            remaining = remaining.checked_add_signed(delta).unwrap();
            let entry = "import a.f\nimport b.g\nimport c.h\nimport d.i\nfn main(){}";
            let a = check_project("e.krm", &mut buf, |path, limit| {
                let mut s = match path {
                    "e.krm" => entry.to_string(),
                    _ => format!("pub fn {}(){{}}", char::from(path.as_bytes()[0] + 5)),
                };
                let cap = if bytes { MAX_BYTES } else { 250_000 };
                let base = if bytes {
                    s.len()
                } else if path == "e.krm" {
                    26
                } else {
                    7
                };
                let count = if path == "d.krm" { remaining } else { cap - 10 };
                remaining -= count;
                s.extend(std::iter::repeat_n(
                    if bytes { ' ' } else { '\n' },
                    count - base,
                ));
                s.truncate(limit);
                Ok(s.into_bytes())
            })
            .unwrap();
            assert_eq!(
                a.diagnostics.len(),
                usize::from(delta > 0),
                "{bytes} {delta} {:?}",
                a.diagnostics
            );
            if delta > 0 {
                assert_eq!(a.diagnostics[0].code, "K0199");
            }
        }
    }
}

#[test]
fn normalized_file_order_and_local_spans() {
    let mut text = String::new();
    let mut order = vec![];
    let a = check_project("main.krm", &mut text, |path, _| {
        order.push(path.to_owned());
        Ok(match path {
            "main.krm" => "import z.f\nimport m.g\nfn main(){oops()}",
            "m.krm" => "import a.h\npub fn g(){bad()}",
            "a.krm" => "\npub fn h(){bad()}",
            "z.krm" => "pub fn f(){bad()}",
            _ => unreachable!(),
        }
        .as_bytes()
        .to_vec())
    })
    .unwrap();
    assert_eq!(order, ["main.krm", "m.krm", "a.krm", "z.krm"]);
    assert_eq!(
        a.diagnostics
            .iter()
            .map(|d| a.source_span(d.span).0)
            .collect::<Vec<_>>(),
        ["a.krm", "m.krm", "main.krm", "z.krm"]
    );
    let d = &a.diagnostics[0];
    assert_eq!(a.source_span(d.span).1.start, 12);
    assert_eq!(a.location(d.span.start), Some((2, 12)));
    assert!(a.render(d).contains("a.krm:2:12"));
}

#[test]
fn transparent_aliases_resolve_imports_before_generic_layouts() {
    let files = [
        ("numbers.krm", "pub type Count = int"),
        (
            "types.krm",
            r#"import numbers.Count as Amount
pub type Counts = Rows
type Rows = List<Amount>
pub struct Sample<T> { pub value: T }
pub type Row = Sample<Counts>
"#,
        ),
    ];
    assert!(
        graph(
            r#"import types.Row
import types.Sample
fn main() {
    let row: Row = Sample(value: [1, 2])
    let values: List<int> = row.value
    let type = values[1]
    print(type)
}"#,
            &files
        )
        .is_empty()
    );
}

#[test]
fn aliases_enforce_visibility_and_reject_cycles() {
    for (entry, files, expected) in [
        (
            "import m.A
fn main() {}",
            &[("m.krm", "type A = int")][..],
            "imported item is private",
        ),
        (
            "import m.A
fn main() {}",
            &[(
                "m.krm",
                "struct Hidden {}
pub type A = List<Hidden>",
            )][..],
            "public interface exposes a private type",
        ),
        (
            "type A = List<B>
type B = A
fn main() {}",
            &[][..],
            "cyclic type alias",
        ),
        (
            r#"type A = int
fn main() { let n: A = "text" }"#,
            &[][..],
            "K1001",
        ),
        (
            r#"type A = int
fn main() { print(A) }"#,
            &[][..],
            "K1004",
        ),
        (
            "type List = int
fn main() {}",
            &[][..],
            "cannot alias a built-in type name",
        ),
        (
            "type A = Missing
fn main() {}",
            &[][..],
            "unknown type",
        ),
    ] {
        let diagnostics = graph(entry, files);
        assert!(
            diagnostics.iter().any(|d| d.contains(expected)),
            "{entry}: {diagnostics:?}"
        );
    }
}
