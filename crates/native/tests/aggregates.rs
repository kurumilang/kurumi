#![cfg(all(target_os = "linux", target_arch = "x86_64", target_env = "gnu"))]

use kurumi_compiler::{check, mir};
use std::{fs, path::Path, process::Command};

#[test]
fn identity_handoff_and_terminal_failure() {
    let source = br#"
struct Leaf{s:str}
struct Pair{n:int,l:Leaf,r:str}
fn transform(p:Pair,q:Leaf,t:str)->Pair {
    let k="K"
    if true{return Pair(n:p.n,l:q,r:k)}
    return p
}
fn main(){
    var p=Pair(n:42,l:Leaf(s:"A"),r:"B")
    p=transform(p,p.l,"T")
    print(p.l.s)
    print(p.r)
}"#;
    let recursive = br#"
struct Leaf{s:str}
struct Pair{n:int,l:Leaf,r:str}
fn build(x:Leaf,y:Leaf,i:int)->Pair {
    if i==0{return Pair(n:12,l:x,r:"K")}
    return build(x,y,i-1)
}
fn main(){
    var p=Pair(n:42,l:Leaf(s:"A"),r:"B")
    p=build(p.l,p.l,2)
    print(p.r)
}"#;
    let branches = br#"
struct Empty{}
struct Item{value:str,tag:bool,bits:int,pad:Empty,other:str}
fn empty(v:Empty)->Empty{return v}
fn choose(flag:bool, pad:Empty)->Item {
    let a="A"
    let b="B"
    var picked="?"
    if flag {
        let probe="T"
        picked=a
    } else {
        let probe="F"
        picked=b
    }
    let x=Item(other:"O",tag:flag,pad:pad,bits:140737488347136,value:picked+"!")
    let after="M"
    return x
}
fn visit(flag:bool){
    let got=choose(flag,empty(Empty()))
    if got.tag==flag && got.bits==140737488347136 {
        print(got.value)
        print(got.other)
    }
}
fn main(){
    visit(true)
    visit(false)
}"#;
    let options = br#"
fn sink(a:str,b:str,c:unit)->str??{return None}
fn escape()->str??{
    return sink("a","b",match Some(()) {
        Some(_)=>{return Some(Some("c"))},
        None=>{return None},
    })
}
fn choose(x:str??)->str??{
    return match x {Some(s)=>Some(s),None=>None}
}
fn main(){
    var z=escape()
    z=choose(z)
    let d="d"
    z=Some(None)
    z=choose(z)
    let e="e"
    z=None
    z=choose(z)
    let f="f"
}"#;
    let results = br#"
struct Pair{a:str,b:str,u:unit}
fn gate(fail:bool)->Result<unit,str?>{
    if fail{return Err(Some("E"))}
    return Ok(())
}
fn work(fail:bool)->Result<Pair,str?>{
    return Ok(Pair(a:"A",b:"B",u:gate(fail)?))
}
fn main(){
    var z=work(false)
    z=work(true)
    let poll="P"
    match z {Ok(p)=>print(p.a),Err(e)=>match e {Some(s)=>print(s),None=>()}}
}"#;
    let switches = br#"
fn main(){
    var x:Result<str,int>=Ok("A")
    var y:Result<int,str>=Err("B")
    let poll1="1"
    x=Err(7)
    let poll2="2"
    y=Ok(8)
    let poll3="3"
    x=Ok("C")
    y=Err("D")
    let poll4="4"
    match x {Ok(a)=>print(a),Err(_)=>()}
    match y {Ok(_)=>(),Err(b)=>print(b)}
}"#;
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "handoff-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("support.c"), kurumi_native::SUPPORT).unwrap();
    fs::write(dir.join("runtime.a"), kurumi_native::RUNTIME).unwrap();

    // Replay the same independent slot expectations across a module boundary.
    let (library, entry) = std::str::from_utf8(results)
        .unwrap()
        .split_once("fn main")
        .unwrap();
    let library = library
        .replace("struct Pair{a:", "pub struct Pair{pub a:")
        .replace("fn work", "pub fn work");
    let entry = format!("import lib.work\nfn main{entry}");
    for (src, modes) in [
        (
            source.as_slice(),
            &[0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 12][..],
        ),
        (recursive.as_slice(), &[9]),
        (branches.as_slice(), &[13, 14]),
        (options.as_slice(), &[15, 16, 17, 18, 19, 20, 21, 22, 23]),
        (
            results.as_slice(),
            &[24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35],
        ),
        (switches.as_slice(), &[36]),
        (
            entry.as_bytes(),
            &[24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35],
        ),
    ] {
        let observer: &[u8] = if modes[0] >= 24 {
            include_bytes!("results.c")
        } else {
            include_bytes!("aggregate.c")
        };
        fs::write(dir.join("oracle.c"), observer).unwrap();
        let p = if src == entry.as_bytes() {
            let mut text = String::new();
            let a = kurumi_compiler::check_project("main.krm", &mut text, |path, _| {
                Ok(if path == "lib.krm" {
                    library.as_bytes()
                } else {
                    src
                }
                .to_vec())
            })
            .unwrap();
            assert!(a.diagnostics.is_empty(), "{:?}", a.diagnostics);
            mir::lower(&a).unwrap()
        } else {
            mir::lower(&check("fixture", src)).unwrap()
        };
        for release in [false, true] {
            fs::write(
                dir.join("test.o"),
                kurumi_native::object(&p, release).unwrap(),
            )
            .unwrap();
            let link = Command::new("/usr/bin/cc")
            .current_dir(&dir)
            .args([
                "-O2",
                "-fPIE",
                "-pie",
                "-Wall",
                "-Wextra",
                "-Werror",
                "-Wl,--wrap=kr_enter_v1,--wrap=kr_leave_v1,--wrap=kr_alloc_v1,--wrap=kr_detach_v1,--wrap=kr_runtime_v1,--wrap=kr_words_v1",
                "test.o",
                "support.c",
                "oracle.c",
                "runtime.a",
                "-static-libgcc",
                "-lm",
                "-o",
                "app",
            ])
            .output()
            .unwrap();
            assert!(link.status.success(), "{link:?}");
            for &mode in modes {
                let out = Command::new(dir.join("app"))
                    .current_dir(&dir)
                    .env_clear()
                    .env("MODE", mode.to_string())
                    .output()
                    .unwrap();
                let status = match mode {
                    0 | 9 | 13 | 15 | 24 | 36 => 0,
                    1..=4 | 16..=21 | 25..=30 => 70,
                    _ => 71,
                };
                assert_eq!(
                    out.status.code(),
                    Some(status),
                    "mode {mode}, optimized {release}: {out:?}"
                );
                if mode == 24 {
                    assert_eq!(out.stdout, b"E\n");
                } else if mode == 36 {
                    assert_eq!(out.stdout, b"C\nD\n");
                } else if mode == 13 {
                    assert_eq!(out.stdout, b"A!\nO\nB!\nO\n");
                } else if mode == 9 {
                    assert_eq!(out.stdout, b"K\n");
                } else if mode == 0 || mode == 11 {
                    assert_eq!(out.stdout, b"A\nK\n");
                } else {
                    assert!(out.stdout.is_empty());
                }
                if status == 71 {
                    assert!(out.stderr.ends_with(b"fatal runtime invariant failure\n"));
                    assert_eq!(
                        out.stderr
                            .split(|b| *b == b'\n')
                            .filter(|line| *line == b"fatal runtime invariant failure")
                            .count(),
                        1
                    );
                }
            }
        }
    }
    fs::remove_dir_all(dir).unwrap();
}
