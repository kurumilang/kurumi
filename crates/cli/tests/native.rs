#![cfg(all(target_os = "linux", target_arch = "x86_64", target_env = "gnu"))]

use std::{
    fs,
    os::unix::{fs::symlink, process::ExitStatusExt},
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

struct Project(PathBuf);
impl Project {
    fn new(name: &str) -> Self {
        let path =
            Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{}-{name}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn cli(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_kurumi"))
            .args(args)
            .current_dir(&self.0)
            .env("TMPDIR", &self.0)
            .output()
            .unwrap()
    }

    fn build(&self, src: &str, release: bool) -> PathBuf {
        let name = if release { "fast.krm" } else { "debug.krm" };
        fs::write(self.0.join(name), src).unwrap();
        let output = if release {
            self.cli(&["build", "--release", name])
        } else {
            self.cli(&["build", name])
        };
        assert!(output.status.success(), "{output:?}");
        self.0.join(name).with_extension("")
    }

    fn compare(&self, src: &str, status: i32, stdout: &[u8], stderr: &str) {
        for release in [false, true] {
            let program = self.build(src, release);
            let output = Command::new(&program)
                .env_clear()
                .env("PATH", "/nonexistent")
                .output()
                .unwrap();
            assert_eq!(output.status.code(), Some(status), "{src} {output:?}");
            assert_eq!(output.stdout, stdout, "{src}");
            assert_eq!(output.stderr, stderr.as_bytes(), "{src}");
            fs::remove_file(program).unwrap();
        }
    }
}
impl Drop for Project {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn assert_hardened_elf(program: &Path) {
    let elf = Command::new("readelf")
        .env("LC_ALL", "C")
        .args(["-W", "-h", "-l", "-d", "-S", "-r"])
        .arg(program)
        .output()
        .expect("ELF inspection requires GNU readelf (binutils) on PATH");
    assert!(
        elf.status.success(),
        "readelf failed for {}: {}",
        program.display(),
        String::from_utf8_lossy(&elf.stderr)
    );
    let report = String::from_utf8(elf.stdout).unwrap();
    let mut loads = 0;
    let mut nx = false;
    let mut dynamic = false;
    let mut pie = false;
    let mut now = false;
    let mut relro = None;
    let mut got = false;
    let mut slots = false;
    let mut protected = Vec::new();
    let hex = |s: &str| u64::from_str_radix(s.trim_start_matches("0x"), 16).unwrap();

    // GNU readelf -W keeps each segment, section and relocation on one line.
    for line in report.lines() {
        let fields: Vec<_> = line.split_whitespace().collect();
        match fields.as_slice() {
            ["Type:", "DYN", ..] => dynamic = true,
            ["LOAD" | "GNU_STACK", _, _, _, _, _, flags @ .., _] => {
                let flags = flags.concat();
                if fields[0] == "LOAD" {
                    loads += 1;
                    assert!(!(flags.contains('W') && flags.contains('E')), "W+X: {line}");
                } else {
                    nx = flags == "RW";
                }
            }
            ["GNU_RELRO", _, address, _, _, size, ..] => {
                let start = hex(address);
                relro = Some(start..start.checked_add(hex(size)).unwrap());
            }
            [_, "(FLAGS_1)", flags @ ..] => {
                pie = flags.contains(&"PIE");
                now |= flags.contains(&"NOW");
            }
            [offset, _, "R_X86_64_JUMP_SLOT" | "R_X86_64_GLOB_DAT", ..] => {
                slots = true;
                protected.push((hex(offset), 8, line));
            }
            _ => {}
        }
        now |= fields.contains(&"BIND_NOW") || fields.contains(&"(BIND_NOW)");
        for tag in ["TEXTREL", "(TEXTREL)", "(RPATH)", "(RUNPATH)"] {
            assert!(!fields.contains(&tag), "unexpected dynamic tag: {line}");
        }
        // Section indices may occupy one or two columns.
        if let Some(i) = fields
            .iter()
            .position(|s| matches!(*s, ".got" | ".got.plt"))
            && fields.get(i + 1) == Some(&"PROGBITS")
        {
            got |= fields[i] == ".got";
            protected.push((hex(fields[i + 2]), hex(fields[i + 4]), line));
        }
    }
    assert!(
        loads > 0 && nx && dynamic && pie,
        "LOAD count={loads}, NX={nx}, DYN={dynamic}, PIE={pie}"
    );
    assert!(now, "missing immediate binding (BIND_NOW or NOW)");
    assert!(got && slots, "missing GOT or dynamic relocation targets");
    let range = relro.expect("missing GNU_RELRO segment");
    // The loader protects only complete trailing pages on Linux x86-64.
    let protected_end = range.end & !4095;
    for (start, size, line) in protected {
        assert!(
            size > 0
                && start >= range.start
                && start
                    .checked_add(size)
                    .is_some_and(|end| end <= protected_end),
            "outside GNU_RELRO {range:#x?}: {line}"
        );
    }
}

#[test]
fn generated_executables_have_full_relro() {
    let p = Project::new("relro");
    for release in [false, true] {
        let program = p.build(r#"fn main(){print("ready")}"#, release);
        assert_hardened_elf(&program);
        let output = Command::new(program).output().unwrap();
        assert!(output.status.success(), "{output:?}");
        assert_eq!(output.stdout, b"ready\n");
        assert!(output.stderr.is_empty());
    }
}

#[test]
fn literals_and_output() {
    let p = Project::new("strings");
    p.compare(
        r#"fn main(){
        print("Hello, World!")
        print("İstanbul\0🦀")
        print("")
        print("a\\b\t\"c\"\r\n")
        if same("abc\0x") == "abc\0x" && "abc\0x" != "abc\0y" && "abc" != "abc\0" {
            print("bytes")
        }
    }
    fn same(x:str)->str{return x}"#,
        0,
        "Hello, World!\nİstanbul\0🦀\n\na\\b\t\"c\"\r\n\nbytes\n".as_bytes(),
        "",
    );
    let bin = p.build("fn main(){print(\"test\")}", false);
    let out = Command::new(bin)
        .stdout(Stdio::from(
            fs::OpenOptions::new()
                .write(true)
                .open("/dev/full")
                .unwrap(),
        ))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(70));
    assert_eq!(out.stderr, b"runtime error at byte 10: output failed\n");
}

#[test]
fn recursion_and_branches() {
    let p = Project::new("flow");
    p.compare(
        r#"fn main(){
        var n = 3
        let old = n
        n += n
        var text = "bad"
        if even(n) && old == 3 {
            if fact(n) == 720 {text = "ok"} else {text = "wrong"}
        } else {text="fail"}
        print(text)
        if choose(true, false) {print("yes")}
        if choose(false, true) {print("no")}
    }
    fn choose(a:bool,b:bool)->bool{if a {return !b} else {return false}}
    fn fact(n:i64)->int{if n <= 1 {return 1}
        return n * fact(n-1)}
    fn even(n:int)->bool{if n==0 {return true} else {return odd(n-1)}}
    fn odd(n:int)->bool{if n==0 {return false}
        return even(n-1)}"#,
        0,
        b"ok\nyes\n",
        "",
    );
}

#[test]
fn abi_order_and_stack_arguments() {
    let p = Project::new("abi");
    p.compare(
        r#"fn main(){
        let u=print("start")
        print(pick(u,mark("a"),mark("b"),2,true,"c",4,false,"d",6))
        return done(u)
    }
    fn mark(x:str)->str{print(x)
        return x}
    fn done(u:unit){return u}
    fn pick(u:unit,a:str,b:str,n:int,t:bool,c:str,k:int,f:bool,d:str,m:int)->str{
        if a=="a" && b=="b" && n+k==m && t && !f && c=="c" {return d}
        return "bad"
    }"#,
        0,
        b"start\na\nb\nd\n",
        "",
    );
}

#[test]
fn short_circuit_and_integer_edges() {
    let p = Project::new("edges");
    p.compare(
        r#"fn main(){
        let min= -((0009223372036854775808))
        let max= 9223372036854775807
        if min<0 && min<=min && max>0 && max>=max && min!=max && min+max == -1 {print("bounds")}
        if true || 1/0 == 0 {print("or")}
        if false && --9223372036854775808==1 {print("wrong")}
        if !(false && side()) && (true || side()) {print("and")}
        if -7/3 == -2 && -7%3 == -1 && min/1==min && min%1==0 {print("signed")}
        if true == !false && false != true {print("bool")}
    }
    fn side()->bool{print("wrong")
    return false}"#,
        0,
        b"bounds\nor\nand\nsigned\nbool\n",
        "",
    );
}

#[test]
fn failures_propagate_without_running_later_statements() {
    let p = Project::new("errors");
    for (expr, op, reason) in [
        ("9223372036854775807+1", "+", "integer overflow"),
        ("-9223372036854775808-1", "-1", "integer overflow"),
        ("3037000500*3037000500", "*", "integer overflow"),
        ("--9223372036854775808", "--", "integer overflow"),
        ("1/0", "/", "zero divisor"),
        ("1%0", "%", "zero divisor"),
        ("-9223372036854775808/-1", "/", "integer overflow"),
        ("-9223372036854775808%-1", "%", "integer overflow"),
    ] {
        let src = format!(
            "fn main(){{print(\"before\")\nlet x=f()\nprint(\"after\")}}\nfn f()->int{{return {expr}}}"
        );
        let at = src.rfind(op).unwrap();
        p.compare(
            &src,
            70,
            b"before\n",
            &format!("runtime error at byte {at}: {reason}\n"),
        );
    }
    let src = "fn main(){var n=9223372036854775807\nn+=1}";
    p.compare(
        src,
        70,
        b"",
        &format!(
            "runtime error at byte {}: integer overflow\n",
            src.find("+=").unwrap()
        ),
    );
}

#[test]
fn stack_probes_and_exhaustion() {
    let p = Project::new("stack");
    for release in [false, true] {
        let mut src = String::from("fn main(){\n");
        for i in 0..1500 {
            src.push_str(&format!("let v{i}={i}\n"));
        }
        src.push_str("if v1499==1499 {print(\"ok\")} }");
        let bin = p.build(&src, release);
        let out = Command::new("objdump")
            .arg("-d")
            .arg(&bin)
            .output()
            .unwrap();
        assert!(out.status.success());
        let asm = String::from_utf8(out.stdout).unwrap();
        let frame = asm.split("<kr_main_v1>:").nth(1).unwrap();
        let probe = frame.split_once("$0x1000,%rsp").unwrap().1;
        assert!(probe.lines().nth(1).unwrap().contains("(%rsp)"));
        assert!(probe.lines().take(5).any(|line| line.contains("jne")));
        assert_eq!(Command::new(&bin).output().unwrap().stdout, b"ok\n");
        fs::remove_file(bin).unwrap();
        let recurse = p.build("fn main(){recurse()}\nfn recurse(){recurse()}", release);
        let output = Command::new("timeout")
            .args(["5", "prlimit", "--core=0", "--stack=262144", "--"])
            .arg(recurse)
            .output()
            .unwrap();
        assert_eq!(output.status.signal(), Some(11), "{output:?}");
        assert!(output.stdout.is_empty());
    }
}

#[test]
fn run_and_publication_are_isolated() {
    let p = Project::new("isolation");
    let path = p.0.join("hello; echo x.krm");
    let name = path.file_name().unwrap().to_str().unwrap();
    let src = "fn main(){print(\"fresh\")}";
    fs::write(&path, src).unwrap();
    let run = p.cli(&["run", name]);
    assert!(run.status.success(), "{run:?}");
    assert_eq!(run.stdout, b"fresh\n");
    assert_eq!(fs::read_dir(&p.0).unwrap().count(), 1);
    let target = path.with_extension("");
    symlink(&path, &target).unwrap();
    assert_eq!(p.cli(&["build", name]).status.code(), Some(2));
    assert_eq!(fs::read_to_string(&path).unwrap(), src);
    fs::remove_file(&target).unwrap();
    fs::write(&path, "fn main(){print(1)}").unwrap();
    for cmd in ["build", "run"] {
        let fail = p.cli(&[cmd, name]);
        assert_eq!(fail.status.code(), Some(1));
        assert!(fail.stdout.is_empty());
        assert!(!target.exists());
    }
    fs::write(&path, "fn main(){let x=1/0}").unwrap();
    assert_eq!(p.cli(&["run", name]).status.code(), Some(70));
    assert_eq!(fs::read_dir(&p.0).unwrap().count(), 1);
}

#[test]
fn native_parameter_limit_is_a_source_error() {
    let project = Project::new("parameters");
    let params = (0..257)
        .map(|i| format!("p{i}:int"))
        .collect::<Vec<_>>()
        .join(",");
    fs::write(
        project.0.join("app.krm"),
        format!("fn f({params}){{}}fn main(){{}}"),
    )
    .unwrap();
    assert!(project.cli(&["check", "app.krm"]).status.success());
    for command in ["build", "run"] {
        let output = project.cli(&[command, "app.krm"]);
        assert_eq!(output.status.code(), Some(1));
        assert_eq!(
            output.stderr,
            b"error: native function exceeds 16384 locals, 4096 blocks or 256 parameters\n"
        );
        assert_eq!(fs::read_dir(&project.0).unwrap().count(), 1);
    }
}

#[test]
fn relative_output_survives_collision_without_staging_files() {
    let project = Project::new("relative");
    let path = project.build("fn main(){}", false);
    let original = fs::read(&path).unwrap();
    fs::write(project.0.join("debug.krm"), "fn main(){print(\"changed\")}").unwrap();
    let output = project.cli(&["build", "debug.krm"]);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(fs::read(path).unwrap(), original);
    assert_eq!(fs::read_dir(project.0.as_path()).unwrap().count(), 2);
}

#[test]
fn managed_strings_and_branch_joins() {
    let p = Project::new("managed");
    p.compare(
        r#"fn main(){
        let x = choose(true, "İ" + "\0", "unused")
        let y = choose(false, "", "🦀")
        var s = x + y
        s = s + s
        if s == "İ\0🦀İ\0🦀" && x != y { print("" + s + "") }
        print(x)
    }
    fn choose(flag:bool, a:str, b:str)->str{
        var result = b
        if flag { result = a + "" } else { result = "" + result }
        return result
    }"#,
        0,
        "İ\0🦀İ\0🦀\nİ\0\n".as_bytes(),
        "",
    );
}

#[test]
fn native_heap_pressure_and_live_input_exhaustion() {
    let p = Project::new("pressure");
    let mut src = String::from("fn main(){var x=\"a\"\n");
    // At 32 MiB, cumulative charges including headers exceed 64 MiB.
    // Reclaiming earlier values must leave both reads of x valid.
    src.push_str(&"x=x+x\n".repeat(25));
    src.push_str("if x!=\"\" {print(\"collected\")}\n");
    let offset = src.len() + 3;
    src.push_str("x=x+x\nprint(x)}");
    p.compare(
        &src,
        70,
        b"collected\n",
        &format!("runtime error at byte {offset}: heap exhausted\n"),
    );
}

#[test]
fn formatting_preserves_tokens_comments_and_execution() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let project = Project::new("format");
    let file = project.0.join("main.krm");
    let input = concat!(
        " // İstanbul  \r\nfn main( ){\r\n\tvar n:int= - 2\n",
        "n+=3- -1 // value\n if ! (n!=2)&&true{\n",
        "print(\n\"//  🦀\\0\"+ // keep\r\n\"!\"\n)\n}else{print(\"bad\")}\n}//end"
    );
    let expected = concat!(
        "// İstanbul  \r\nfn main() {\r\n    var n: int = -2\n",
        "    n += 3 - -1 // value\n    if !(n != 2) && true {\n",
        "        print(\n            \"//  🦀\\0\" + // keep\r\n                \"!\"\n",
        "        )\n    } else { print(\"bad\") }\n} //end"
    );
    fs::write(&file, input).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o640)).unwrap();
    let before = project.cli(&["run", "main.krm"]);
    assert!(before.status.success(), "{before:?}");
    assert_eq!(before.stdout, "//  🦀\0!\n".as_bytes());
    assert_eq!(
        project.cli(&["fmt", "--check", "main.krm"]).status.code(),
        Some(1)
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), input);
    assert!(project.cli(&["fmt", "main.krm"]).status.success());
    assert_eq!(fs::read_to_string(&file).unwrap(), expected);
    let tokens = |s: &str| {
        let checked = kurumi_compiler::check("main.krm", s.as_bytes());
        assert!(checked.diagnostics.is_empty());
        checked
            .tokens
            .iter()
            .map(|t| (t.kind, s[t.span.start..t.span.end].to_owned()))
            .collect::<Vec<_>>()
    };
    assert_eq!(tokens(input), tokens(expected));
    let metadata = file.metadata().unwrap();
    assert_eq!(metadata.mode() & 0o777, 0o640);
    assert!(
        project
            .cli(&["fmt", "--check", "main.krm"])
            .status
            .success()
    );
    assert!(project.cli(&["fmt", "main.krm"]).status.success());
    assert_eq!(metadata.ino(), file.metadata().unwrap().ino());
    assert_eq!(before, project.cli(&["run", "main.krm"]));
}

#[test]
fn formatter_refuses_invalid_or_unsafe_replacement() {
    let p = Project::new("fmt-errors");
    let path = p.0.join("a.krm");
    for src in [b"fn main( {".as_slice(), b"import x.*", b"\xff"] {
        fs::write(&path, src).unwrap();
        assert_eq!(p.cli(&["fmt", "a.krm"]).status.code(), Some(1));
        assert_eq!(fs::read(&path).unwrap(), src);
    }
    let text = "fn main(){}";
    fs::write(&path, text).unwrap();
    let locked = fs::File::open(&path).unwrap();
    locked.lock().unwrap();
    assert_eq!(p.cli(&["fmt", "a.krm"]).status.code(), Some(2));
    drop(locked);
    symlink("a.krm", p.0.join("b.krm")).unwrap();
    assert_eq!(p.cli(&["fmt", "b.krm"]).status.code(), Some(2));
    fs::hard_link(&path, p.0.join("c.krm")).unwrap();
    assert_eq!(p.cli(&["fmt", "a.krm"]).status.code(), Some(2));
    assert_eq!(fs::read_to_string(path).unwrap(), text);
    assert_eq!(fs::read_dir(&p.0).unwrap().count(), 3);
}

#[test]
fn formatting_respects_source_size_limit() {
    let p = Project::new("format-limit");
    let path = p.0.join("main.krm");
    let prefix = "fn main(){//";
    let source = format!(
        "{prefix}{}\n}}",
        "a".repeat(kurumi_compiler::MAX_BYTES - prefix.len() - 2)
    );
    fs::write(&path, &source).unwrap();
    let result = p.cli(&["fmt", "main.krm"]);
    assert_eq!(result.status.code(), Some(1));
    assert_eq!(result.stderr, b"error: formatted source exceeds 4 MiB\n");
    assert_eq!(fs::read_to_string(path).unwrap(), source);
}

#[test]
fn aggregate_values_and_formatting() {
    let p = Project::new("aggregates");
    let src = r#"struct Empty{}
struct Leaf{ok:bool,n:int,text:str}
struct P{a:Leaf,b:Leaf,empty:Empty,done:unit,}
fn side(s:str)->Leaf{
print(s)
return Leaf(text:s,ok:true,n:42)
}
fn pass(x:Empty)->Empty{return x}
fn swap(p:P,i:int)->P{
if i==0{return p}
return swap(P(a:p.b,b:p.a,empty:pass(p.empty),done:p.done),i-1)
}
fn main(){
var p=P(b:side("β"),a:side("A"),empty:Empty(),done:(),)
let old=p
p=swap(p,3)
if p.a.ok && p.b.n==42{
print(p.a.text+old.a.text)
}
return p.done
}"#;
    let path = p.0.join("fmt.krm");
    fs::write(&path, src).unwrap();
    let out = p.cli(&["fmt", "fmt.krm"]);
    assert!(out.status.success(), "{out:?}");
    assert!(p.cli(&["fmt", "--check", "fmt.krm"]).status.success());
    let formatted = fs::read_to_string(path).unwrap();
    assert!(formatted.contains("p.a.text + old.a.text"));
    for input in [src, &formatted] {
        p.compare(input, 0, "β\nA\nβA\n".as_bytes(), "");
    }
}

#[test]
fn scalar_argument_compatibility() {
    let p = Project::new("scalar-arity");
    let mut src = String::from("fn main(){");
    let mut functions = String::new();
    for n in 254..=256 {
        let params = (0..n)
            .map(|i| format!("v{i}:int"))
            .collect::<Vec<_>>()
            .join(",");
        let args = (0..n).map(|i| i.to_string()).collect::<Vec<_>>().join(",");
        functions += &format!("fn f{n}({params})->int{{return v{}}}", n - 1);
        src += &format!("if f{n}({args})=={}{{print(\"ok\")}}\n", n - 1);
    }
    p.compare(&(src + "}" + &functions), 0, b"ok\nok\nok\n", "");
}

#[test]
fn mixed_argument_word_limits() {
    let project = Project::new("mixed-arity");
    for words in 255..=257 {
        // Pair occupies two ABI words, so even 257 stays within 256 source parameters.
        let mut params = String::from("p:Pair");
        let mut args = String::from("Pair(n:40,text:\"ok\")");
        for i in 0..words - 2 {
            params.push_str(&format!(",a{i}:int"));
            args.push_str(&format!(",{i}"));
        }
        let last = words - 3;
        for aggregate in [false, true] {
            let (ty, value, projection) = if aggregate {
                ("Pair", format!("Pair(n:p.n+a{last},text:p.text)"), ".n")
            } else {
                ("int", format!("p.n+a{last}"), "")
            };
            let src = format!(
                "struct Pair{{n:int,text:str}} fn f({params})->{ty}{{return {value}}}
                 fn main(){{if f({args}){projection}=={}{{print(\"ok\")}}}}",
                40 + last
            );
            if words <= 256 {
                project.compare(&src, 0, b"ok\n", "");
                continue;
            }
            let path = project.0.join("limit.krm");
            fs::write(&path, src).unwrap();
            assert!(project.cli(&["check", "limit.krm"]).status.success());
            for options in [
                &["build", "limit.krm"][..],
                &["build", "--release", "limit.krm"],
            ] {
                let out = project.cli(options);
                assert_eq!(out.status.code(), Some(1));
                assert_eq!(
                    out.stderr,
                    b"error: K1110: native signature exceeds 256 explicit argument words\n"
                );
                assert!(!path.with_extension("").exists());
            }
        }
    }
}

#[test]
fn option_match_control_flow_and_replacement() {
    Project::new("options").compare(
        r#"
struct Box{ text:str?,flag:bool? }
fn skip()->str{print("wrong")
return "wrong"}
fn take(a:str,b:unit,c:str)->str{return a}
fn wrap(x:Box?,n:int)->Box? {
    if n>0{return wrap(x,n-1)}
    return x
}
fn test(x:int?)->str{
    let bypass=true || match x {Some(_)=>{return "wrong"},None=>{return "wrong"}}
    let mixed=match x {None=>{return "absent"},Some(n)=>n}
    if bypass && mixed==1{
        return take("before",match x {Some(_)=>{return "ok"},None=>{return "wrong"}},skip())
    }
    return "other"
}
fn main(){
    var x:Box?=Some(Box(flag:Some(true),text:Some("λ\0")))
    x=wrap(x,3)
    match x {
        Some(b)=>match b.text {
            Some(s)=>match b.flag {Some(v)=>{if v {print(s+"!")}},None=>()},
            None=>(),
        },
        None=>(),
    }
    x=None
    let nested:Box??=Some(x)
    match nested {Some(inner)=>match inner {Some(_)=>(),None=>print("inner")},None=>()}
    match Some(()) {Some(u)=>u,None=>()}
    print(test(None))
    print(test(Some(1)))
    var a="old"
    print(take(a,match x {Some(_)=>(),None=>{a="new"}},a))
    print(a)
    var n=2
    n+=match x {None=>match Some(1) {Some(_)=>3,None=>{return}},Some(_)=>0}
    if n==5{print("sum")}
}"#,
        0,
        "λ\0!\ninner\nabsent\nok\nold\nnew\nsum\n".as_bytes(),
        "",
    );
}

#[test]
fn option_formatting_preserves_angles_and_comparisons() {
    let p = Project::new("option-format");
    let file = p.0.join("o.krm");
    fs::write(&file,"fn main(){\r\nlet x:Option < Option <int> > =Some(None)\r\nlet y:Option<int?>=x // keep\r\nlet z:int ? ?=y\r\nmatch z{Some(_)=>{if 3>=2{print(\"ok\")}},None=>()}\r\n}").unwrap();
    let out = p.cli(&["fmt", "o.krm"]);
    assert!(out.status.success(), "{out:?}");
    let s = fs::read_to_string(file).unwrap();
    assert!(s.contains("Option<Option<int>> = Some(None)\r\n    let y: Option<int?> = x // keep\r\n    let z: int?? = y"),"{s}");
    assert!(s.contains("Some(_) => { if 3 >= 2"));
    assert!(p.cli(&["fmt", "--check", "o.krm"]).status.success());
    p.compare(&s, 0, b"ok\n", "");
}

#[test]
fn result_propagation_and_formatting() {
    let p = Project::new("result-propagation");
    let src = r#"struct Data{n:int}
fn write(fail:bool)->Result<unit,str>{
    if fail{return Err("λ\0")}
    print("write")
    return Ok(())
}
fn nested()->Result<Result<Data,str>,str>{return Ok(Ok(Data(n:3)))}
fn run(fail:bool)->Result<int,str>{
    let r:Result<unit,str>=Ok(())
    r?
    write(fail) ? // propagate
    let v:int=-nested() ? ? .n
    let w:int=Ok(4)?-1
    return Ok(w-v)
}
fn main(){
    match run(false){Ok(n)=>{if n==6{print("done")}},Err(e)=>print(e)}
    match run(true){Ok(_)=>print("wrong"),Err(e)=>print(e+"!")}
}"#;
    let output = "write\ndone\nλ\0!\n".as_bytes();
    p.compare(src, 0, output, "");
    let path = p.0.join("result.krm");
    fs::write(&path, src.replace('\n', "\r\n")).unwrap();
    assert!(p.cli(&["fmt", "result.krm"]).status.success());
    let formatted = fs::read_to_string(path).unwrap();
    for text in [
        "Result<Result<Data, str>, str>",
        "Result<unit, str> = Ok(())",
        "write(fail)? // propagate\r\n",
        "-nested()??.n",
        "Ok(4)? - 1",
    ] {
        assert!(formatted.contains(text), "{formatted}");
    }
    assert!(p.cli(&["fmt", "--check", "result.krm"]).status.success());
    p.compare(&formatted, 0, output, "");
}

#[test]
fn result_edges_skip_later_effects() {
    let p = Project::new("result-effects");
    p.compare(
        r#"
struct Pair{a:str,b:str}
fn next()->Result<bool,str>{print("once")
return Err("stop")}
fn skipped()->str{print("wrong")
return "bad"}
fn consume(a:str,b:bool,c:str)->str{return a}
fn step(n:int)->Result<str,str>{
    if n==0{return Ok(consume("held",next()?,skipped()))}
    if n==1{if next()?{return Ok("wrong")}}
    if n==2{let p=Pair(a:Err("field")?,b:skipped())}
    if n==3{return Ok(match Some(1){Some(_)=>Err("arm")?,None=>"wrong"})}
    if n==4{let b=false && next()?
    let c=true || next()?
    if !b && c{return Ok("bypass")}}
    if n==5{let b=true && next()?}
    return Ok("wrong")
}
fn show(v:Result<str,str>){match v{Ok(s)=>print(s),Err(e)=>print(e)}}
fn main(){
    show(step(0))
    show(step(1))
    show(step(2))
    show(step(3))
    show(step(4))
    show(step(5))
}"#,
        0,
        b"once\nstop\nonce\nstop\nfield\narm\nbypass\nonce\nstop\n",
        "",
    );
    let src = "fn fault()->Result<int,int>{return Ok(1/0)}fn main(){match fault(){Ok(_)=>(),Err(_)=>print(\"caught\")}}";
    p.compare(
        src,
        70,
        b"",
        &format!(
            "runtime error at byte {}: zero divisor\n",
            src.find('/').unwrap()
        ),
    );
}

#[test]
fn result_payload_replacement_and_recursive_propagation() {
    Project::new("result-replace").compare(
        r#"
fn flip(x:Result<str,int>)->Result<str,int>{
    return match x {Ok(_)=>Err(3),Err(_)=>Ok("text")}
}
fn deep(n:int)->Result<bool,Result<str?,int>>{
    if n==0{return Err(Ok(Some("deep")))}
    return Ok(deep(n-1)?)
}
fn main(){
    var x:Result<str,int>=Ok("start")
    x=flip(x)
    x=flip(x)
    match x {Ok(v)=>print(v),Err(_)=>()}
    var y:Result<int,str>=Err("before")
    y=Ok(2)
    y=Err("after")
    match y {Ok(_)=>(),Err(e)=>print(e)}
    match deep(5){Ok(_)=>(),Err(e)=>match e {Ok(v)=>match v{Some(s)=>print(s),None=>()},Err(_)=>()}}
    let tag:Result<unit,unit>=Err(())
    match tag {Err(u)=>u,Ok(_)=>()}
}"#,
        0,
        b"text\nafter\ndeep\n",
        "",
    );
}

#[test]
fn module_resolution_failures_and_aliases() {
    use std::os::unix::fs::PermissionsExt;
    let p = Project::new("modules");
    let absent = p.cli(&["check", "missing.krm"]);
    assert_eq!(absent.status.code(), Some(2));
    let err = String::from_utf8(absent.stderr).unwrap();
    assert!(
        err.contains("missing.krm") && !err.contains("procfs"),
        "{err}"
    );
    let main = p.0.join("main.krm");
    let lib = p.0.join("lib.krm");
    fs::write(&main, "import lib.f\nfn main(){f()}").unwrap();
    let missing = p.cli(&["check", "main.krm"]);
    assert_eq!(missing.status.code(), Some(1));
    let err = String::from_utf8(missing.stderr).unwrap();
    assert!(
        err.contains("K1107") && err.contains("main.krm:1:1"),
        "{err}"
    );
    fs::write(&lib, "pub fn f(){}").unwrap();
    fs::set_permissions(&lib, fs::Permissions::from_mode(0o000)).unwrap();
    let mut denied = Command::new(env!("CARGO_BIN_EXE_kurumi"));
    denied.current_dir(&p.0).args(["check", "main.krm"]);
    if fs::File::open(&lib).is_ok() {
        use std::os::unix::process::CommandExt;
        denied.uid(65534);
    }
    let out = denied.output().unwrap();
    fs::set_permissions(&lib, fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    let denied = String::from_utf8_lossy(&out.stderr);
    assert!(
        denied.contains("Permission denied") && !denied.contains("procfs"),
        "{denied}"
    );
    fs::write(&main, "import lib.f as x\nimport lib.f as y\nfn main(){}").unwrap();
    let out = p.cli(&["check", "main.krm"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("K1107"));
    fs::write(&main, "import lib.f\nimport dup.f as g\nfn main(){}").unwrap();
    fs::hard_link(&lib, p.0.join("dup.krm")).unwrap();
    assert_eq!(p.cli(&["check", "main.krm"]).status.code(), Some(2));
    fs::write(&main, "import linked.f\nfn main(){}").unwrap();
    symlink(&lib, p.0.join("linked.krm")).unwrap();
    symlink(&p.0, p.0.join("dir")).unwrap();
    for file in ["linked.krm", "main.krm", "dir/main.krm"] {
        assert_eq!(p.cli(&["check", file]).status.code(), Some(2));
    }
    fs::write(&main, "import dir.lib.f\nfn main(){}").unwrap();
    assert_eq!(p.cli(&["check", "main.krm"]).status.code(), Some(2));
    for bad in ["..lib.f", "/lib.f", "lib.*", "lib.f as x extra", "lib.\nf"] {
        fs::write(&main, format!("import {bad}\nfn main(){{}}")).unwrap();
        assert_eq!(p.cli(&["check", "main.krm"]).status.code(), Some(1));
    }
}

#[test]
fn module_formatter_is_isolated_and_syntax_only() {
    let p = Project::new("format-module");
    let path = p.0.join("lib.krm");
    fs::write(
        &path,
        "import a . b . f as g // local\npub struct S{pub n:int}\npub fn f(){print(1)}",
    )
    .unwrap();
    assert!(p.cli(&["fmt", "lib.krm"]).status.success());
    assert_eq!(
        fs::read_to_string(path).unwrap(),
        "import a.b.f as g // local\npub struct S { pub n: int }\npub fn f() { print(1) }"
    );
    assert!(p.cli(&["fmt", "--check", "lib.krm"]).status.success());
}

#[test]
fn module_calls_and_fault_locations() {
    let p = Project::new("module-calls");
    fs::create_dir(p.0.join("types")).unwrap();
    fs::write(p.0.join("types/data.krm"), "pub struct S{pub s:str}").unwrap();
    fs::write(
        p.0.join("a.krm"),
        r#"import types.data.S as X
pub fn make()->Result<X?,str>{return Ok(Some(X(s:"✓"+"!")))}"#,
    )
    .unwrap();
    fs::write(p.0.join("b.krm"),r#"import types.data.S as Y
pub fn use_it(x:Result<Option<Y>,str>){match x {Ok(v)=>match v{Some(y)=>print(y.s),None=>()},Err(e)=>print(e)}}"#).unwrap();
    p.compare(
        "import a.make\nimport b.use_it as consume\nfn main(){consume(make())}",
        0,
        "✓!\n".as_bytes(),
        "",
    );
    let bad = "pub fn fail(){let x=2/0}";
    for module in ["a", "b"] {
        fs::write(p.0.join(format!("{module}.krm")), bad).unwrap();
    }
    for which in ["a", "b"] {
        p.compare(
            &format!("import a.fail as a\nimport b.fail as b\nfn main(){{{which}()}}"),
            70,
            b"",
            &format!("runtime error at {which}.krm:byte 21: zero divisor\n"),
        );
    }
}
