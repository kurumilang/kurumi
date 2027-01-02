#![cfg(all(target_os = "linux", target_arch = "x86_64", target_env = "gnu"))]

use std::{
    fs,
    os::unix::fs::symlink,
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
fn print_integers_and_booleans() {
    let p = Project::new("print-scalars");
    p.compare(
        r#"fn main() {
        print(0)
        print(42)
        print(-1)
        print(9223372036854775807)
        print(-9223372036854775808)
        print(true)
        print(false)
        print(2 + 3 == 5)
    }"#,
        0,
        b"0\n42\n-1\n9223372036854775807\n-9223372036854775808\ntrue\nfalse\ntrue\n",
        "",
    );
    for src in ["fn main(){print(42)}", "fn main(){print(true)}"] {
        let bin = p.build(src, false);
        let out = Command::new(&bin)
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
        fs::remove_file(bin).unwrap();
    }
}

#[test]
fn write_and_flush_return_io_result() {
    let p = Project::new("write-flush");
    p.compare(
        r#"fn emit() -> Result<unit, IoError> {
        write("Name: ")?
        write(42)?
        write(" ")?
        write(true)?
        write(" ")?
        write(false)?
        flush()?
        return Ok(())
    }
    fn main() {
        match emit() {
            Ok(_) => {},
            Err(e) => print(e.message),
        }
    }"#,
        0,
        b"Name: 42 true false",
        "",
    );
    // Flush failure against /dev/full returns Err(IoError) rather than crashing.
    let src = r#"fn run() -> Result<unit, IoError> {
        write("hello")?
        flush()?
        return Ok(())
    }
    fn main() {
        match run() {
            Ok(_) => {},
            Err(e) => {
                if e.code == 2 && e.message == "flush failed" {
                    let x = 1 / 0
                }
            },
        }
    }"#;
    let bin = p.build(src, false);
    let out = Command::new(&bin)
        .stdout(Stdio::from(
            fs::OpenOptions::new()
                .write(true)
                .open("/dev/full")
                .unwrap(),
        ))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(70));
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .contains("zero divisor")
    );
    fs::remove_file(bin).unwrap();
}

#[test]
fn conversions_and_string_formatting() {
    let p = Project::new("conversions-format");
    p.compare(
        r#"fn show_parse(raw: str) {
        match int(raw) {
            Ok(n) => print(format("ok:{}", n)),
            Err(e) => print(format("err:{}:{}:{}", e.code, e.position, e.message)),
        }
    }
    fn side(label: str) -> str {
        print(label)
        return label
    }
    fn main() {
        print(str(0))
        print(str(-9223372036854775808))
        print(str(9223372036854775807))
        print(str(true))
        print(str(false))
        print(str("İstanbul🦀"))
        print(format("{} = {} ({}) {{braces}} %s %d", "score", 95, true))
        print(format("plain text"))
        print(format("{} then {}", side("first"), side("second")))
        show_parse("0")
        show_parse("0042")
        show_parse("+17")
        show_parse("-9223372036854775808")
        show_parse("9223372036854775807")
        show_parse("")
        show_parse("-")
        show_parse(" 42")
        show_parse("42x")
        show_parse("9223372036854775808")
        show_parse("-9223372036854775809")
    }"#,
        0,
        concat!(
            "0\n",
            "-9223372036854775808\n",
            "9223372036854775807\n",
            "true\n",
            "false\n",
            "İstanbul🦀\n",
            "score = 95 (true) {braces} %s %d\n",
            "plain text\n",
            "first\n",
            "second\n",
            "first then second\n",
            "ok:0\n",
            "ok:42\n",
            "ok:17\n",
            "ok:-9223372036854775808\n",
            "ok:9223372036854775807\n",
            "err:1:0:empty input\n",
            "err:2:1:invalid integer character\n",
            "err:2:0:invalid integer character\n",
            "err:2:2:invalid integer character\n",
            "err:3:18:integer overflow\n",
            "err:3:19:integer overflow\n",
        )
        .as_bytes(),
        "",
    );
}

#[test]
fn read_line_eof_crlf_utf8_and_errors() {
    use std::io::Write;
    let p = Project::new("read-line");
    let src = r#"fn next_line() {
        match read_line() {
            Ok(opt) => {
                match opt {
                    Some(line) => print(format("line:[{}]", line)),
                    None => print("eof"),
                }
            },
            Err(e) => print(format("err:{}:{}", e.code, e.message)),
        }
    }
    fn main() {
        next_line()
        next_line()
        next_line()
        next_line()
        next_line()
        next_line()
    }"#;
    for release in [false, true] {
        let bin = p.build(src, release);
        // Normal line, blank line, CRLF Turkish+emoji line, final line without LF, then repeated EOF.
        let mut child = Command::new(&bin)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all("hello\n\nİstanbul🦀\r\nlast".as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        assert_eq!(
            String::from_utf8(out.stdout).unwrap(),
            "line:[hello]\nline:[]\nline:[İstanbul🦀]\nline:[last]\neof\neof\n"
        );
        assert!(out.stderr.is_empty());

        // Invalid UTF-8 produces Err(IoError { code: 4, message: "invalid UTF-8" }) and continues cleanly.
        let mut child = Command::new(&bin)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(b"bad\xffline\nok\n")
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        assert_eq!(
            String::from_utf8(out.stdout).unwrap(),
            "err:4:invalid UTF-8\nline:[ok]\neof\neof\neof\neof\n"
        );
        assert!(out.stderr.is_empty());

        fs::remove_file(bin).unwrap();
    }
}

#[test]
fn ergonomic_input_to_int_expect_and_unwrap_or() {
    use std::io::Write;
    let p = Project::new("ergonomics");
    let src = r#"fn main() {
        let name = input("Name: ")
        let score = to_int(input("Score: "))
        let fallback = unwrap_or(int("bad"), -1)
        let ok_val = expect(int("100"), "must parse")
        let missing: int? = None
        let opt_val = unwrap_or(missing, 7)
        print(format("{} {} {} {} {}", name, score, fallback, ok_val, opt_val))
    }"#;
    for release in [false, true] {
        let bin = p.build(src, release);
        let mut child = Command::new(&bin)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all("Kurumi\n95\n".as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        assert_eq!(
            String::from_utf8(out.stdout).unwrap(),
            "Name: Score: Kurumi 95 -1 100 7\n"
        );
        assert!(out.stderr.is_empty());

        // EOF on input() exits cleanly with 70 and explicit message.
        let mut child = Command::new(&bin)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        drop(child.stdin.take());
        let out = child.wait_with_output().unwrap();
        assert_eq!(out.status.code(), Some(70));
        assert!(
            String::from_utf8(out.stderr)
                .unwrap()
                .contains("unexpected end of input")
        );

        // Invalid integer in to_int() exits cleanly with 70, never silently returns 0.
        let mut child = Command::new(&bin)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(b"Kurumi\nabc\n")
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert_eq!(out.status.code(), Some(70));
        assert!(
            String::from_utf8(out.stderr)
                .unwrap()
                .contains("invalid integer character")
        );

        fs::remove_file(bin).unwrap();
    }

    // expect() on Err reports the custom message and exits 70.
    let fail_bin = p.build(
        r#"fn main() {
            let n = expect(int("nope"), "score must be numeric")
            print(n)
        }"#,
        false,
    );
    let out = Command::new(&fail_bin).output().unwrap();
    assert_eq!(out.status.code(), Some(70));
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .contains("score must be numeric")
    );
    fs::remove_file(fail_bin).unwrap();
}

#[test]
fn fstring_interpolation_and_formatting() {
    let p = Project::new("fstring");
    let src = r#"fn trace(s: str) -> str {
    print(s)
    return s
}
fn main() {
    let name = "Kurumi"
    let version = 1
    print(f"Hello, {name}! Version: {version}")
    print(f"Math: {2 + 3 * 4}, ok: {version >= 1}, {{escaped}}")
    print(f"UTF-8: İstanbul🦀 {trace("a")} then {trace("b")}")
    print(f"")
    print(f"plain %s")
}"#;
    p.compare(
        src,
        0,
        concat!(
            "Hello, Kurumi! Version: 1\n",
            "Math: 14, ok: true, {escaped}\n",
            "a\n",
            "b\n",
            "UTF-8: İstanbul🦀 a then b\n",
            "\n",
            "plain %s\n",
        )
        .as_bytes(),
        "",
    );
    // Formatter preserves f-strings idempotently.
    let path = p.0.join("interp.krm");
    fs::write(&path, src).unwrap();
    assert!(p.cli(&["fmt", "--check", "interp.krm"]).status.success());
}

#[test]
fn else_if_and_compound_assignments() {
    let p = Project::new("elif-compound");
    let src = r#"fn grade(score: int) -> str {
    if score >= 90 {
        return "A"
    } else if score >= 80 {
        return "B"
    } else if score >= 70 {
        return "C"
    } else {
        return "F"
    }
}
fn main() {
    var x = 10
    x -= 3
    x *= 6
    x /= 2
    print(f"{x} {grade(95)} {grade(82)} {grade(70)} {grade(50)}")
}"#;
    p.compare(src, 0, b"21 A B C F\n", "");
    let path = p.0.join("elif.krm");
    fs::write(&path, src).unwrap();
    assert!(p.cli(&["fmt", "--check", "elif.krm"]).status.success());
}

#[test]
fn loops_ranges_break_continue_and_gc() {
    let p = Project::new("loops");
    let src = r#"fn find_first_even(limit: int) -> int {
    var i = 1
    loop {
        if i > limit {
            return -1
        }
        if i % 2 == 0 {
            return i
        }
        i += 1
    }
}
fn sum_checked(n: int) -> Result<int, str> {
    var total = 0
    for i in 1..=n {
        if i == 4 {
            continue
        }
        if i == 7 {
            break
        }
        total += i
    }
    return Ok(total)
}
fn main() {
    var w = 0
    var acc = 0
    while w < 5 {
        acc += w
        w += 1
    }
    print(acc)
    print(find_first_even(5))
    print(find_first_even(1))
    print(expect(sum_checked(10), "sum"))

    // Reversed / empty ranges execute zero iterations.
    var empty = 0
    for x in 5..3 {
        empty += 1
    }
    for x in 5..=3 {
        empty += 1
    }
    print(empty)

    // Inclusive range up to i64::MAX must not overflow.
    var high_count = 0
    for hi in 9223372036854775806..=9223372036854775807 {
        high_count += 1
    }
    print(high_count)

    // Nested loops with break/continue + GC string churn inside loop.
    var pairs = 0
    var last = ""
    for a in 0..4 {
        for b in 0..4 {
            if b == 1 {
                continue
            }
            if b == 3 {
                break
            }
            pairs += 1
            last = f"{a}:{b}"
        }
    }
    print(f"{pairs} {last}")
}"#;
    p.compare(src, 0, b"10\n2\n-1\n17\n0\n2\n8 3:2\n", "");
    let path = p.0.join("loops.krm");
    fs::write(&path, src).unwrap();
    assert!(p.cli(&["fmt", "--check", "loops.krm"]).status.success());
}

#[test]
fn cfg_gc_roots_across_nested_loops_returns_and_propagation() {
    let p = Project::new("cfg-gc-loops");
    let src = r#"fn step(i: int, fail_at: int) -> Result<str, str> {
    if i == fail_at {
        return Err(f"boom-{i}")
    }
    return Ok(f"ok-{i}")
}
fn nested_early_return(target: int) -> str {
    var outer_live = "outer"
    for a in 0..4 {
        var inner_live = f"{outer_live}-{a}"
        for b in 0..4 {
            let temp = f"{inner_live}-{b}"
            if a == 2 && b == target {
                return temp
            }
            if b == 1 {
                continue
            }
            if b == 3 {
                break
            }
        }
    }
    return outer_live
}
fn loop_propagate(fail_at: int) -> Result<str, str> {
    var last = "init"
    var i = 0
    while i < 5 {
        let s = step(i, fail_at)?
        last = s
        i += 1
    }
    return Ok(last)
}
fn side_default() -> int {
    print("eager-default")
    return 99
}
fn main() {
    print(nested_early_return(2))
    print(nested_early_return(9))
    match loop_propagate(3) {
        Ok(s) => print(s),
        Err(e) => print(f"err:{e}"),
    }
    match loop_propagate(9) {
        Ok(s) => print(s),
        Err(e) => print(f"err:{e}"),
    }
    // Verify unwrap_or eager evaluation of both arguments.
    let v = unwrap_or(int("7"), side_default())
    print(v)
}"#;
    p.compare(
        src,
        0,
        b"outer-2-2\nouter\nerr:boom-3\nok-4\neager-default\n7\n",
        "",
    );
}

#[test]
fn f64_arithmetic_comparisons_aggregates_and_ieee754() {
    let p = Project::new("f64-core");
    let src = r#"struct Vec2 {
    x: f64,
    y: f64,
}
fn add_vec(a: Vec2, b: Vec2) -> Vec2 {
    return Vec2(x: a.x + b.x, y: a.y + b.y)
}
fn maybe_half(x: f64) -> Option<f64> {
    if x < 0.0 {
        return None
    }
    return Some(x / 2.0)
}
fn checked_div(a: f64, b: f64) -> Result<f64, str> {
    if b == 0.0 {
        return Err("zero")
    }
    return Ok(a / b)
}
fn main() {
    var x: f64 = 1.25
    let y = 2.5e-1
    x += y
    x -= 0.5
    x *= 3.0
    x /= 1.5
    print(x == 2.0)
    print(-x == -2.0)

    let v = add_vec(Vec2(x: 1.5, y: -0.5), Vec2(x: 2.5, y: 0.5))
    print(v.x == 4.0 && v.y == 0.0)
    print(unwrap_or(maybe_half(5.0), -1.0) == 2.5)
    print(unwrap_or(maybe_half(-1.0), -1.0) == -1.0)
    print(unwrap_or(checked_div(9.0, 2.0), 0.0) == 4.5)

    // IEEE 754 NaN, infinity, and -0.0 semantics.
    let nan = 0.0 / 0.0
    let inf = 1.0 / 0.0
    let ninf = -1.0 / 0.0
    let nz = -0.0
    print(nan == nan)
    print(nan != nan)
    print(nan < 0.0)
    print(inf > 1e300)
    print(ninf < -1e300)
    print(nz == 0.0)
}"#;
    p.compare(
        src,
        0,
        b"true\ntrue\ntrue\ntrue\ntrue\ntrue\nfalse\ntrue\nfalse\ntrue\ntrue\ntrue\n",
        "",
    );
    let path = p.0.join("f64_core.krm");
    fs::write(&path, src).unwrap();
    assert!(p.cli(&["fmt", "--check", "f64_core.krm"]).status.success());
}

#[test]
fn f64_io_formatting_and_checked_conversions() {
    let p = Project::new("f64-io-conv");
    let src = r#"fn show_int_conv(x: f64) {
    match int(x) {
        Ok(n) => print(f"ok:{n}"),
        Err(e) => print(f"err:{e.code}:{e.message}"),
    }
}
fn show_float_parse(raw: str) {
    match float(raw) {
        Ok(x) => print(f"ok:{x}"),
        Err(e) => print(f"err:{e.code}:{e.position}:{e.message}"),
    }
}
fn main() {
    print(0.0)
    print(-0.0)
    print(3.5)
    print(0.0 / 0.0)
    print(1.0 / 0.0)
    print(-1.0 / 0.0)
    print(str(float(42)))
    print(format("x={} y={}", 1.25, -2.5))
    print(f"interp:{to_float("2.5e-3")}")

    // Checked float -> int (truncation toward zero + i64 boundary checks).
    show_int_conv(3.9)
    show_int_conv(-3.9)
    show_int_conv(-9223372036854775808.0)
    show_int_conv(9223372036854775808.0)
    show_int_conv(0.0 / 0.0)
    show_int_conv(1.0 / 0.0)

    // Checked str -> float.
    show_float_parse("3.5")
    show_float_parse("-1.25e2")
    show_float_parse("")
    show_float_parse("3.5x")
    show_float_parse("1e500")
}"#;
    p.compare(
        src,
        0,
        concat!(
            "0.0\n",
            "-0.0\n",
            "3.5\n",
            "NaN\n",
            "inf\n",
            "-inf\n",
            "42\n",
            "x=1.25 y=-2.5\n",
            "interp:0.0025\n",
            "ok:3\n",
            "ok:-3\n",
            "ok:-9223372036854775808\n",
            "err:3:float out of int range\n",
            "err:2:cannot convert NaN to int\n",
            "err:3:cannot convert infinity to int\n",
            "ok:3.5\n",
            "ok:-125\n",
            "err:1:0:empty input\n",
            "err:2:3:invalid float character\n",
            "err:3:0:float overflow\n",
        )
        .as_bytes(),
        "",
    );
}

#[test]
fn std_math_functions_and_constants() {
    let p = Project::new("std-math");
    let src = r#"import std.math.abs
import std.math.min
import std.math.max
import std.math.sqrt
import std.math.pow
import std.math.floor
import std.math.ceil
import std.math.round
import std.math.sin
import std.math.cos
import std.math.tan
import std.math.log
import std.math.log10
import std.math.exp
import std.math.PI
import std.math.E

fn main() {
    print(abs(-7))
    print(abs(-3.5))
    print(min(3, 9))
    print(max(3, 9))
    print(min(1.5, -2.5))
    print(max(1.5, -2.5))
    print(sqrt(9.0))
    print(sqrt(-1.0))
    print(pow(2.0, 10.0))
    print(floor(2.9))
    print(ceil(2.1))
    print(round(2.5))
    print(round(3.5))
    print(sin(0.0) == 0.0)
    print(cos(0.0) == 1.0)
    print(tan(0.0) == 0.0)
    print(abs(log(E) - 1.0) < 1e-12)
    print(abs(log10(1000.0) - 3.0) < 1e-12)
    print(abs(exp(1.0) - E) < 1e-12)
    print(abs(PI - 3.141592653589793) < 1e-12)
}"#;
    p.compare(
        src,
        0,
        concat!(
            "7\n", "3.5\n", "3\n", "9\n", "-2.5\n", "1.5\n", "3\n", "NaN\n", "1024\n", "2\n",
            "3\n", "2\n", "4\n", "true\n", "true\n", "true\n", "true\n", "true\n", "true\n",
            "true\n",
        )
        .as_bytes(),
        "",
    );
    // abs(i64::MIN) triggers controlled overflow exit 70.
    let bin = p.build(
        "import std.math.abs\nfn main() { let x = abs(-9223372036854775808)\n print(x) }",
        false,
    );
    let out = Command::new(&bin).output().unwrap();
    assert_eq!(out.status.code(), Some(70));
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .contains("integer overflow")
    );
    fs::remove_file(bin).unwrap();
}

#[test]
fn tuples_nested_aggregates_and_gc_strings() {
    let p = Project::new("tuples");
    let src = r#"struct Point {
    x: f64,
    y: f64,
}
fn swap(pair: (str, int)) -> (int, str) {
    return (pair.1, pair.0)
}
fn make_opt(ok: bool) -> Option<(str, f64)> {
    if ok {
        return Some(("pi", 3.14))
    }
    return None
}
fn main() {
    let pair = ("Kurumi", 42)
    let swapped = swap(pair)
    print(f"{swapped.0} {swapped.1}")
    let single: (int,) = (99,)
    print(single.0)
    let nested = ((Point(x: 1.5, y: 2.5), "origin"), true)
    print(f"{nested.0.0.x} {nested.0.0.y} {nested.0.1} {nested.1}")
    let res = expect(make_opt(true), "expected tuple")
    print(f"{res.0}={res.1}")
}"#;
    p.compare(src, 0, b"42 Kurumi\n99\n1.5 2.5 origin true\npi=3.14\n", "");
    let path = p.0.join("tuples.krm");
    fs::write(&path, src).unwrap();
    assert!(p.cli(&["fmt", "--check", "tuples.krm"]).status.success());
}

#[test]
fn lists_methods_indexing_aggregates_and_for_in() {
    let p = Project::new("lists");
    let src = r#"struct Student {
    name: str,
    score: int,
}
fn build_names() -> List<str> {
    var xs: List<str> = []
    for i in 0..10 {
        xs.push(f"item-{i}")
    }
    return xs
}
fn main() {
    let names = ["Niri", "Kurumi", "Melis"]
    for name in names {
        print(name)
    }

    var numbers = [10, 20, 30]
    numbers.push(40)
    numbers[1] = 25
    numbers.insert(1, 15)
    let removed = numbers.remove(2)
    print(f"{numbers[0]} {numbers[1]} {removed} {numbers.len()} {numbers.contains(40)} {numbers.contains(99)}")
    print(unwrap_or(numbers.get(10), -1))
    print(unwrap_or(numbers.pop(), -1))
    numbers.clear()
    print(f"{numbers.len()} {numbers.is_empty()}")

    // Resized list of managed strings returned from function.
    let grown = build_names()
    print(f"{grown.len()} {grown[0]} {grown[9]} {grown.contains("item-5")}")

    // Nested List<List<int>> and List<Student> with managed strings.
    let matrix = [[1, 2], [3, 4]]
    print(f"{matrix[0][1]} {matrix[1][0]}")
    var roster = [Student(name: "Ayşe", score: 92)]
    roster.push(Student(name: "Can", score: 85))
    for s in roster {
        print(f"{s.name}:{s.score}")
    }
}"#;
    p.compare(
        src,
        0,
        concat!(
            "Niri\n",
            "Kurumi\n",
            "Melis\n",
            "10 15 25 4 true false\n",
            "-1\n",
            "40\n",
            "0 true\n",
            "10 item-0 item-9 true\n",
            "2 3\n",
            "Ayşe:92\n",
            "Can:85\n",
        )
        .as_bytes(),
        "",
    );
    let path = p.0.join("lists.krm");
    fs::write(&path, src).unwrap();
    assert!(p.cli(&["fmt", "--check", "lists.krm"]).status.success());

    // Out-of-bounds indexing exits 70 cleanly.
    for bad in [
        "fn main() { let xs = [1, 2]\n print(xs[2]) }",
        "fn main() { let xs = [1, 2]\n print(xs[-1]) }",
    ] {
        let bin = p.build(bad, false);
        let out = Command::new(&bin).output().unwrap();
        assert_eq!(out.status.code(), Some(70));
        assert!(
            String::from_utf8(out.stderr)
                .unwrap()
                .contains("index out of bounds")
        );
        fs::remove_file(bin).unwrap();
    }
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
        // E3.1 controlled stack exhaustion catches runaway recursion cleanly before
        // touching the OS guard page (exit code 70, no SIGSEGV), while inline stack probes
        // remain verified above via objdump.
        assert_eq!(output.status.code(), Some(70), "{output:?}");
        assert!(
            String::from_utf8_lossy(&output.stderr)
                .contains("stack overflow: call stack limit exceeded"),
            "{output:?}"
        );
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
    fs::write(&path, "fn main(){print(())}").unwrap();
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
fn emit_step(fail:bool)->Result<unit,str>{
    if fail{return Err("λ\0")}
    print("write")
    return Ok(())
}
fn nested()->Result<Result<Data,str>,str>{return Ok(Ok(Data(n:3)))}
fn run(fail:bool)->Result<int,str>{
    let r:Result<unit,str>=Ok(())
    r?
    emit_step(fail) ? // propagate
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
        "emit_step(fail)? // propagate\r\n",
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

#[test]
fn single_word_collection_access_keeps_dynamic_bounds_checks() {
    let p = Project::new("scalar-collection-index");
    p.compare(
        r#"fn main() {
    var list = [11, 12]
    var array: Array<int, 2> = [21, 22]
    for i in 0..2 {
        list[i] = list[i] * 2
        array[i] = array[i] + 10
    }
    print(f"{list[0]} {list[1]} {array[0]} {array[1]}")
}"#,
        0,
        b"22 24 31 32\n",
        "",
    );
    for (decl, operation, index) in [
        ("var items = [11, 12]", "print(items[i])", 2),
        ("var items = [11, 12]", "items[i] = 3", -1),
        ("var items: Array<int, 2> = [11, 12]", "print(items[i])", -1),
        ("var items: Array<int, 2> = [11, 12]", "items[i] = 3", 2),
    ] {
        let source = format!(
            "fn index() -> int {{ return {index} }}\nfn main() {{\n{decl}\nlet i = index()\n{operation}\n}}"
        );
        for release in [false, true] {
            let bin = p.build(&source, release);
            let run = Command::new(&bin).output().unwrap();
            assert_eq!(run.status.code(), Some(70));
            assert!(String::from_utf8_lossy(&run.stderr).contains("index out of bounds"));
            fs::remove_file(bin).unwrap();
        }
    }
}

#[test]
fn split_preserves_retained_parts_under_allocation_pressure() {
    let p = Project::new("split-retained");
    p.compare(
        r#"fn main() {
    let original = "🦀α".repeat(2)
    let unchanged = original.split("—")
    let fields = "—α——β—".split("—")
    let overlapping = "aaaaa".split("aa")
    let empty = "".split(",")
    let csv = "a,b,c,d,e,f,g,h,i,j,k,l,m,n,o,p,q,r,s,t"
    var total = 0
    for _i in 0..20000 { total += csv.split(",").len() }
    print(total)
    print(unchanged.join("|"))
    print(fields.join("|"))
    print(overlapping.join("|"))
    print(empty.len())
    print(empty[0].is_empty())
}"#,
        0,
        "400000\n🦀α🦀α\n|α||β|\n||a\n1\ntrue\n".as_bytes(),
        "",
    );
}

#[test]
fn utf8_string_methods_split_replace_and_join() {
    let p = Project::new("utf8-strings");
    let source = r#"fn main() {
    let tr = "İstanbul"
    print(tr.len())
    print(tr.byte_len())
    let emoji = "hi🦀"
    print(emoji.len())
    print(emoji.byte_len())
    let comb = "é"
    print(comb.len())
    print(comb.byte_len())
    print("".is_empty())
    print("x".is_empty())
    print(tr.contains("stan"))
    print(tr.contains(""))
    print(tr.contains("xyz"))
    print(tr.starts_with("İst"))
    print(tr.ends_with("bul"))
    let padded = "  \t\n Kurumi   "
    print(f"[{padded.trim()}]")
    print("çğöşü".to_upper())
    print("ÇĞÖŞÜ".to_lower())
    print("Hello, Kurumi!".to_upper())
    print("Hello, Kurumi!".to_lower())
    print("aaaa".replace("aa", "b"))
    print("a-b-c".replace("-", "::"))
    print("ab".replace("", "-"))
    let parts = "one,two,,three".split(",")
    print(parts.len())
    print(parts.join("|"))
    let mb = "α—β—γ".split("—")
    print(mb.join("/"))
    let chars = "a🦀b".split("")
    print(chars.len())
    print(chars.join("."))
    let empty_list: List<str> = []
    let joined_empty = empty_list.join(",")
    print(f"({joined_empty})")
    let sp = "  hi  "
    print(f"[{sp.trim_start()}]")
    print(f"[{sp.trim_end()}]")
    print("ab".repeat(3))
    print("ab".repeat(0))
    print(unwrap_or("İstanbul🦀!".find("🦀"), -1))
    print(unwrap_or("İstanbul🦀!".find("xyz"), -1))
    print("İstanbul🦀!".substring(0, 4))
    print("İstanbul🦀!".substring(8, 9))
}
"#;
    let expected = concat!(
        "8\n",
        "9\n",
        "3\n",
        "6\n",
        "2\n",
        "3\n",
        "true\n",
        "false\n",
        "true\n",
        "true\n",
        "false\n",
        "true\n",
        "true\n",
        "[Kurumi]\n",
        "ÇĞÖŞÜ\n",
        "çğöşü\n",
        "HELLO, KURUMI!\n",
        "hello, kurumi!\n",
        "bb\n",
        "a::b::c\n",
        "-a-b-\n",
        "4\n",
        "one|two||three\n",
        "α/β/γ\n",
        "3\n",
        "a.🦀.b\n",
        "()\n",
        "[hi  ]\n",
        "[  hi]\n",
        "ababab\n",
        "\n",
        "8\n",
        "-1\n",
        "İsta\n",
        "🦀\n",
    );
    p.compare(source, 0, expected.as_bytes(), "");
    fs::write(p.0.join("strings.krm"), source).unwrap();
    assert!(p.cli(&["fmt", "strings.krm"]).status.success());
    assert!(p.cli(&["fmt", "--check", "strings.krm"]).status.success());

    // Negative test: join is only valid on List<str>
    let bad = Project::new("utf8-strings-bad");
    fs::write(
        bad.0.join("main.krm"),
        "fn main() {\n    let xs = [1, 2]\n    print(xs.join(\",\"))\n}\n",
    )
    .unwrap();
    let out = bad.cli(&["check", "main.krm"]);
    assert!(!out.status.success());
}

#[test]
fn std_env_and_path_modules() {
    let p = Project::new("std-env-path");
    let source = r#"import std.env.args
import std.env.get as env_get
import std.env.exit
import std.path.join
import std.path.file_name
import std.path.parent
import std.path.extension

fn main() {
    let argv = args()
    print(argv.len())
    if argv.len() >= 3 {
        print(f"arg1={argv[1]} arg2={argv[2]}")
    }
    print(unwrap_or(env_get("KURUMI_TEST_ENV"), "missing"))
    print(unwrap_or(env_get("KURUMI_DOES_NOT_EXIST_999"), "none"))
    print(join("dir", "file.krm"))
    print(join("dir/", "sub/file.krm"))
    print(join("dir", "/abs/path"))
    print(unwrap_or(file_name("/a/b/notes.txt"), "none"))
    print(unwrap_or(file_name("/"), "none"))
    print(unwrap_or(parent("/a/b/notes.txt"), "none"))
    print(unwrap_or(parent("bare.txt"), "none"))
    print(unwrap_or(extension("/a/b/notes.txt"), "none"))
    print(unwrap_or(extension("/a/.gitignore"), "none"))
    if argv.len() >= 2 {
        if argv[1] == "exit42" {
            exit(42)
        }
    }
}
"#;
    fs::write(p.0.join("main.krm"), source).unwrap();
    assert!(p.cli(&["fmt", "main.krm"]).status.success());
    assert!(p.cli(&["fmt", "--check", "main.krm"]).status.success());
    let build = p.cli(&["build", "main.krm"]);
    assert!(build.status.success(), "{build:?}");

    let bin = p.0.join("main");
    let out = Command::new(&bin)
        .args(["hello", "world"])
        .env("KURUMI_TEST_ENV", "kurumi_ok")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let expected = concat!(
        "3\n",
        "arg1=hello arg2=world\n",
        "kurumi_ok\n",
        "none\n",
        "dir/file.krm\n",
        "dir/sub/file.krm\n",
        "/abs/path\n",
        "notes.txt\n",
        "none\n",
        "/a/b\n",
        "none\n",
        "txt\n",
        "none\n",
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), expected);

    let out2 = Command::new(&bin).arg("exit42").output().unwrap();
    assert_eq!(out2.status.code(), Some(42), "{out2:?}");
}

#[test]
fn std_fs_filesystem_operations() {
    let p = Project::new("std-fs");
    let dir = p.0.join("sandbox").to_string_lossy().replace('\\', "/");
    let source = format!(
        r#"import std.fs.create_dir
import std.fs.write_text
import std.fs.append_text
import std.fs.read_text
import std.fs.exists
import std.fs.is_file
import std.fs.is_dir
import std.fs.list_dir
import std.fs.remove_file
import std.path.join

fn main() {{
    let base = "{dir}"
    if !exists(base) {{
        expect(create_dir(base), "mkdir failed")
    }}
    print(exists(base))
    print(is_dir(base))
    print(is_file(base))

    let f1 = join(base, "b_note.txt")
    let f2 = join(base, "a_note.txt")
    expect(write_text(f1, "Merhaba\n"), "write1 failed")
    expect(append_text(f1, "Kurumi 🦀\n"), "append failed")
    expect(write_text(f2, "alpha"), "write2 failed")

    print(is_file(f1))
    print(expect(read_text(f1), "read failed").trim())

    let entries = expect(list_dir(base), "list_dir failed")
    print(entries.join(","))

    expect(remove_file(f2), "remove failed")
    print(exists(f2))

    match read_text(join(base, "missing.txt")) {{
        Ok(_) => print("unexpected"),
        Err(e) => print(f"err:{{e.code}}")
    }}
}}
"#
    );
    let expected = concat!(
        "true\n",
        "true\n",
        "false\n",
        "true\n",
        "Merhaba\nKurumi 🦀\n",
        "a_note.txt,b_note.txt\n",
        "false\n",
        "err:3\n",
    );
    p.compare(&source, 0, expected.as_bytes(), "");
}

#[test]
fn std_time_rand_and_safe_process() {
    let p = Project::new("std-time-rand-proc");
    let source = r#"import std.time.sleep_ms
import std.time.now_unix
import std.time.now_ms
import std.time.format_utc
import std.rand.int_range
import std.rand.float01
import std.process.run as proc_run
import std.process.output as proc_output

fn main() {
    print(format_utc(0))
    let t1 = now_unix()
    let m1 = now_ms()
    sleep_ms(1)
    let m2 = now_ms()
    print(t1 > 1700000000)
    print(m2 >= m1)

    var all_in_range = true
    for i in 0..20 {
        let r = int_range(10, 20)
        if r < 10 || r >= 20 {
            all_in_range = false
        }
        let f = float01()
        if f < 0.0 || f >= 1.0 {
            all_in_range = false
        }
    }
    print(all_in_range)

    let empty_args: List<str> = []
    print(expect(proc_run("/bin/true", empty_args), "true failed"))
    print(expect(proc_run("/bin/false", empty_args), "false failed"))

    let res = expect(proc_output("/bin/echo", ["hello; echo INJECTED"]), "echo failed")
    print(res.0)
    print(res.1.trim())
}
"#;
    let expected = concat!(
        "1970-01-01T00:00:00Z\n",
        "true\n",
        "true\n",
        "true\n",
        "0\n",
        "1\n",
        "0\n",
        "hello; echo INJECTED\n",
    );
    p.compare(source, 0, expected.as_bytes(), "");
}

#[test]
fn tuple_destructuring_and_mutability() {
    let p = Project::new("tuple-destructure");
    let source = r#"fn make_record() -> (str, int, f64) {
    return ("Kurumi", 42, 3.5)
}

fn main() {
    let (name, score, ratio) = make_record()
    print(f"{name}:{score}:{ratio}")

    var (count, label) = (10, "start")
    count += 5
    label = label + "_done"
    print(f"{count}:{label}")

    let (_, only_second) = ("ignored", 99)
    print(only_second)
}
"#;
    let expected = "Kurumi:42:3.5\n15:start_done\n99\n";
    p.compare(source, 0, expected.as_bytes(), "");
    fs::write(p.0.join("destr.krm"), source).unwrap();
    assert!(p.cli(&["fmt", "destr.krm"]).status.success());
    assert!(p.cli(&["fmt", "--check", "destr.krm"]).status.success());

    let bad = Project::new("tuple-destructure-bad");
    fs::write(
        bad.0.join("main.krm"),
        "fn main() {\n    let (a, b) = (1, 2, 3)\n    print(a)\n}\n",
    )
    .unwrap();
    assert!(!bad.cli(&["check", "main.krm"]).status.success());
}

#[test]
fn std_e6_extended_apis() {
    let p = Project::new("std-e6-ext");
    let dir = p.0.join("ext").to_string_lossy().replace('\\', "/");
    let source = format!(
        r#"import std.env.get as env_get
import std.env.set as env_set
import std.env.remove as env_remove
import std.env.current_dir
import std.path.join
import std.path.is_absolute
import std.path.normalize
import std.path.canonicalize
import std.fs.create_dir
import std.fs.exists
import std.fs.write_text
import std.fs.read_text
import std.fs.copy
import std.fs.rename
import std.time.monotonic_ms
import std.time.monotonic_ns
import std.time.sleep_ms
import std.rand.seed
import std.rand.seeded_int_range
import std.process.output_full

fn main() {{
    expect(env_set("KURUMI_SPRINT_VAR", "ok_val"), "set failed")
    print(unwrap_or(env_get("KURUMI_SPRINT_VAR"), "none"))
    expect(env_remove("KURUMI_SPRINT_VAR"), "remove failed")
    print(unwrap_or(env_get("KURUMI_SPRINT_VAR"), "removed"))
    print(!expect(current_dir(), "cwd failed").is_empty())

    print(is_absolute("/a/b"))
    print(is_absolute("a/b"))
    print(normalize("/a/b/../c/./d//"))
    print(normalize("a/b/../../.."))

    let base = "{dir}"
    if !exists(base) {{
        expect(create_dir(base), "mkdir failed")
    }}
    let f1 = join(base, "orig.txt")
    let f2 = join(base, "copy.txt")
    let f3 = join(base, "moved.txt")
    expect(write_text(f1, "payload"), "write failed")
    expect(copy(f1, f2), "copy failed")
    expect(rename(f2, f3), "rename failed")
    print(expect(read_text(f3), "read failed"))
    print(is_absolute(expect(canonicalize(f3), "canon failed")))

    let m1 = monotonic_ms()
    let n1 = monotonic_ns()
    sleep_ms(1)
    print(monotonic_ms() >= m1)
    print(monotonic_ns() >= n1)

    seed(12345)
    let a = seeded_int_range(0, 1000)
    seed(12345)
    let b = seeded_int_range(0, 1000)
    print(a == b)

    let (code, out, err) = expect(
        output_full("/bin/sh", ["-c", "echo out_msg; echo err_msg >&2"]),
        "output_full failed"
    )
    print(f"{{code}}|{{out.trim()}}|{{err.trim()}}")
}}
"#
    );
    let expected = concat!(
        "ok_val\n",
        "removed\n",
        "true\n",
        "true\n",
        "false\n",
        "/a/c/d\n",
        "..\n",
        "payload\n",
        "true\n",
        "true\n",
        "true\n",
        "true\n",
        "0|out_msg|err_msg\n",
    );
    p.compare(&source, 0, expected.as_bytes(), "");
}

#[test]
fn nested_collections_gc_stress_and_aliasing() {
    let p = Project::new("gc-collections-stress");
    let source = r#"struct Bucket {
    label: str,
    items: List<str>
}

fn make_matrix(rows: int, cols: int) -> List<List<int>> {
    var mat: List<List<int>> = []
    for r in 0..rows {
        var row: List<int> = []
        for c in 0..cols {
            row.push(r * 10 + c)
        }
        mat.push(row)
    }
    return mat
}

fn search_bucket(buckets: List<Bucket>, needle: str) -> Result<str, str> {
    for b in buckets {
        for item in b.items {
            if item == needle {
                return Ok(b.label + ":" + item)
            }
        }
    }
    return Err("not found")
}

fn wrap_search(buckets: List<Bucket>, needle: str) -> Result<str, str> {
    let found = search_bucket(buckets, needle)?
    return Ok("[" + found + "]")
}

fn main() {
    // 1. Heavy allocation + resize + clear churn on List<str>
    var churn: List<str> = []
    for round in 0..25 {
        for i in 0..120 {
            churn.push(f"round-{round}-item-{i}-" + "x".repeat(32))
        }
        if round < 24 {
            churn.clear()
        }
    }
    print(churn.len())
    print(churn[0].starts_with("round-24-item-0-"))

    // 2. Nested List<List<int>> returned from function
    let mat = make_matrix(5, 4)
    var sum = 0
    for row in mat {
        for v in row {
            sum += v
        }
    }
    print(sum)

    // 3. List<Bucket> (struct containing str + List<str>) + ? propagation
    var buckets: List<Bucket> = []
    var b0_items: List<str> = ["alpha", "beta"]
    var b1_items: List<str> = ["gamma", "delta"]
    buckets.push(Bucket(label: "first", items: b0_items))
    buckets.push(Bucket(label: "second", items: b1_items))
    print(expect(wrap_search(buckets, "delta"), "search failed"))

    // 4. List<(str, Option<str>)> (tuples with managed Option<str>)
    var pairs: List<(str, str?)> = []
    for i in 0..50 {
        if i % 2 == 0 {
            pairs.push((f"k{i}", Some(f"v{i}")))
        } else {
            pairs.push((f"k{i}", None))
        }
    }
    let (k40, v40) = pairs[40]
    print(f"{k40}={unwrap_or(v40, "none")}")

    // 5. Reference aliasing semantics on List<int>
    var xs = [1, 2, 3]
    let alias = xs
    xs.push(4)
    print(alias.len())
    print(alias[3])
}
"#;
    let expected = concat!(
        "120\n",
        "true\n",
        "430\n",
        "[second:delta]\n",
        "k40=v40\n",
        "4\n",
        "4\n",
    );
    p.compare(source, 0, expected.as_bytes(), "");
}

#[test]
fn user_defined_enums_payloads_gc_and_exhaustive_match() {
    let p = Project::new("user-enums");
    let source = r#"enum Shape {
    Point,
    Circle(f64),
    Rectangle(f64, f64),
}

enum Event {
    Quit,
    Message(str, List<str>),
    Move(Shape),
}

fn area(s: Shape) -> f64 {
    return match s {
        Shape.Point => 0.0,
        Shape.Circle(r) => 3.0 * r * r,
        Shape.Rectangle(w, h) => w * h,
    }
}

fn describe(ev: Event) -> str {
    return match ev {
        Event.Quit => "quit",
        Event.Message(title, tags) => f"{title}:[{tags.join(",")}]",
        Event.Move(sh) => f"area={area(sh)}",
    }
}

fn is_quit(ev: Event) -> bool {
    return match ev {
        Event.Quit => true,
        _ => false,
    }
}

fn main() {
    let p = Shape.Point
    let c = Shape.Circle(2.0)
    let r = Shape.Rectangle(3.0, 4.0)
    print(area(p))
    print(area(c))
    print(area(r))

    let e1 = Event.Quit
    let e2 = Event.Message("alert", ["sec", "gc"])
    let e3 = Event.Move(r)
    print(describe(e1))
    print(describe(e2))
    print(describe(e3))
    print(is_quit(e1))
    print(is_quit(e2))
}
"#;
    let expected = concat!(
        "0.0\n",
        "12\n",
        "12\n",
        "quit\n",
        "alert:[sec,gc]\n",
        "area=12\n",
        "true\n",
        "false\n",
    );
    p.compare(source, 0, expected.as_bytes(), "");
    fs::write(p.0.join("enums.krm"), source).unwrap();
    assert!(p.cli(&["fmt", "enums.krm"]).status.success());
    assert!(p.cli(&["fmt", "--check", "enums.krm"]).status.success());

    // Negative test: non-exhaustive match
    let bad = Project::new("user-enums-bad");
    fs::write(
        bad.0.join("main.krm"),
        "enum Color { Red, Green, Blue }\nfn main() {\n    let c = Color.Red\n    let x = match c { Color.Red => 1, Color.Green => 2 }\n    print(x)\n}\n",
    )
    .unwrap();
    assert!(!bad.cli(&["check", "main.krm"]).status.success());
}

#[test]
fn impl_methods_associated_functions_and_encapsulation() {
    let p = Project::new("impl-methods");
    let source = r#"pub struct User {
    name: str,
    age: int,
}

impl User {
    pub fn new(name: str, age: int) -> User {
        return User(name: name, age: age)
    }

    pub fn greet(self) -> str {
        return f"Hello, {self.name} ({self.age})"
    }

    pub fn birthday(self) -> User {
        return User(name: self.name, age: self.age + 1)
    }
}

enum Status {
    Active(int),
    Closed,
}

impl Status {
    fn label(self) -> str {
        return match self {
            Status.Active(n) => f"active:{n}",
            Status.Closed => "closed",
        }
    }
}

fn main() {
    let u = User.new("Niri", 20)
    print(u.greet())
    let u2 = u.birthday()
    print(u2.greet())
    print(Status.Active(7).label())
    print(Status.Closed.label())
}
"#;
    let expected = concat!(
        "Hello, Niri (20)\n",
        "Hello, Niri (21)\n",
        "active:7\n",
        "closed\n",
    );
    p.compare(source, 0, expected.as_bytes(), "");
    fs::write(p.0.join("methods.krm"), source).unwrap();
    assert!(p.cli(&["fmt", "methods.krm"]).status.success());
    assert!(p.cli(&["fmt", "--check", "methods.krm"]).status.success());

    // Encapsulation check: private method rejected across modules
    let enc = Project::new("impl-encapsulation");
    fs::write(
        enc.0.join("m.krm"),
        "pub struct S { pub x: int }\nimpl S {\n    fn secret(self) -> int { return self.x }\n    pub fn open(self) -> int { return self.secret() }\n}\n",
    )
    .unwrap();
    fs::write(
        enc.0.join("main.krm"),
        "import m.S\nfn main() {\n    let s = S(x: 1)\n    print(s.secret())\n}\n",
    )
    .unwrap();
    assert!(!enc.cli(&["check", "main.krm"]).status.success());
}

#[test]
fn monomorphized_generic_functions_inference_and_limits() {
    let p = Project::new("generics-fn");
    let source = r#"fn identity<T>(value: T) -> T {
    return value
}

fn swap<A, B>(a: A, b: B) -> (B, A) {
    return (b, a)
}

fn wrap_identity<T>(x: T) -> T {
    return identity(x)
}

fn first_or<T>(xs: List<T>, fallback: T) -> T {
    return unwrap_or(xs.get(0), fallback)
}

fn main() {
    print(identity(42))
    print(identity("Kurumi"))
    print(identity<f64>(3.5))
    let (s, n) = swap(10, "ten")
    print(f"{s}:{n}")
    print(wrap_identity("nested"))
    print(first_or([100, 200], 0))
    let empty: List<str> = []
    print(first_or(empty, "default"))
}
"#;
    let expected = concat!(
        "42\n",
        "Kurumi\n",
        "3.5\n",
        "ten:10\n",
        "nested\n",
        "100\n",
        "default\n",
    );
    p.compare(source, 0, expected.as_bytes(), "");
    fs::write(p.0.join("generics.krm"), source).unwrap();
    assert!(p.cli(&["fmt", "generics.krm"]).status.success());
    assert!(p.cli(&["fmt", "--check", "generics.krm"]).status.success());

    // Negative test: infinite recursive generic instantiation is bounded and rejected cleanly
    let bad = Project::new("generics-rec-limit");
    fs::write(
        bad.0.join("main.krm"),
        "fn blow<T>(x: T) -> int {\n    return blow((x, x))\n}\nfn main() {\n    print(blow(1))\n}\n",
    )
    .unwrap();
    let aggregate = bad.cli(&["check", "main.krm"]);
    assert_eq!(aggregate.status.code(), Some(1), "{aggregate:?}");
    assert!(
        String::from_utf8_lossy(&aggregate.stderr).contains("aggregate exceeds"),
        "{aggregate:?}"
    );
    fs::write(
        bad.0.join("main.krm"),
        "fn blow<T>(x: T) -> int { return blow([x]) }\nfn main() { print(blow(1)) }\n",
    )
    .unwrap();
    let failure = bad.cli(&["check", "main.krm"]);
    assert_eq!(failure.status.code(), Some(1), "{failure:?}");
    assert!(
        String::from_utf8_lossy(&failure.stderr).contains("K1101"),
        "{failure:?}"
    );
}

#[test]
fn map_and_set_collections_gc_and_rehash() {
    let p = Project::new("map-set");
    let source = r#"fn main() {
    var scores = Map<str, int>()
    scores.insert("niri", 95)
    scores.insert("kurumi", 99)
    scores.insert("niri", 100)
    print(scores.len())
    print(scores.contains("kurumi"))
    print(scores.contains("missing"))
    print(unwrap_or(scores.get("niri"), -1))
    print(unwrap_or(scores.remove("kurumi"), -1))
    print(scores.len())

    // Trigger multiple rehashes with GC-managed string keys and values
    var big = Map<str, str>()
    for i in 0..80 {
        big.insert(f"key-{i}", f"val-{i}")
    }
    print(big.len())
    print(unwrap_or(big.get("key-42"), "none"))
    let ks = big.keys()
    print(ks.len())
    big.clear()
    print(big.is_empty())

    var seen = Set<str>()
    print(seen.insert("alpha"))
    print(seen.insert("beta"))
    print(seen.insert("alpha"))
    print(seen.len())
    print(seen.contains("beta"))
    print(seen.remove("alpha"))
    print(seen.remove("alpha"))
    print(seen.to_list().len())
}
"#;
    let expected = concat!(
        "2\n", "true\n", "false\n", "100\n", "99\n", "1\n", "80\n", "val-42\n", "80\n", "true\n",
        "true\n", "true\n", "false\n", "2\n", "true\n", "true\n", "false\n", "1\n",
    );
    p.compare(source, 0, expected.as_bytes(), "");
    fs::write(p.0.join("mapset.krm"), source).unwrap();
    assert!(p.cli(&["fmt", "mapset.krm"]).status.success());
    assert!(p.cli(&["fmt", "--check", "mapset.krm"]).status.success());
}

#[test]
fn std_crypto_random_getrandom_csprng() {
    let p = Project::new("std-crypto-random");
    let source = r#"import std.crypto.random.bytes_hex
import std.crypto.random.int_range

fn main() {
    let tok1 = expect(bytes_hex(16), "getrandom failed")
    let tok2 = expect(bytes_hex(16), "getrandom failed")
    print(tok1.len())
    print(tok1 != tok2)

    var ok = true
    for _i in 0..20 {
        let v = expect(int_range(100, 200), "range failed")
        if v < 100 || v >= 200 {
            ok = false
        }
    }
    print(ok)

    match int_range(10, 10) {
        Ok(_) => print("unexpected"),
        Err(e) => print(f"err:{e.code}")
    }
}
"#;
    let expected = "32\ntrue\ntrue\nerr:6\n";
    p.compare(source, 0, expected.as_bytes(), "");
}

#[test]
fn if_let_option_result_and_enum() {
    let p = Project::new("if-let");
    let source = r#"enum Msg {
    Ping,
    Text(str),
}

fn main() {
    var m = Map<str, int>()
    m.insert("a", 42)
    if let Some(v) = m.get("a") {
        print(f"got:{v}")
    } else {
        print("missing")
    }
    if let Some(v) = m.get("b") {
        print(f"unexpected:{v}")
    } else {
        print("b-missing")
    }
    if let Ok(n) = int("123") {
        print(n + 1)
    }
    if let Err(e) = int("bad") {
        print(f"err:{e.code}")
    }
    let msg = Msg.Text("hello")
    if let Msg.Text(body) = msg {
        print(body)
    }
}
"#;
    let expected = "got:42\nb-missing\n124\nerr:2\nhello\n";
    p.compare(source, 0, expected.as_bytes(), "");
}

#[test]
fn generic_structs_and_enums_monomorphization() {
    let p = Project::new("generic-types");
    let source = r#"struct Box<T> {
    value: T,
}

struct Pair<A, B> {
    first: A,
    second: B,
}

enum Either<L, R> {
    Left(L),
    Right(R),
}

fn describe_either(e: Either<int, str>) -> str {
    return match e {
        Either.Left(n) => f"L:{n}",
        Either.Right(s) => f"R:{s}",
    }
}

fn main() {
    let b1 = Box<int>(value: 42)
    let b2 = Box(value: "Kurumi")
    let nested = Box(value: Pair(first: b1.value, second: b2.value))
    print(f"{nested.value.first}:{nested.value.second}")

    let e1: Either<int, str> = Either.Left(7)
    let e2: Either<int, str> = Either.Right("ok")
    print(describe_either(e1))
    print(describe_either(e2))
}
"#;
    let expected = "42:Kurumi\nL:7\nR:ok\n";
    p.compare(source, 0, expected.as_bytes(), "");
    fs::write(p.0.join("gen_types.krm"), source).unwrap();
    assert!(p.cli(&["fmt", "gen_types.krm"]).status.success());
    assert!(p.cli(&["fmt", "--check", "gen_types.krm"]).status.success());
}

#[test]
fn rust_native_bridge_v1_types_handles_panic_and_abi_mismatch() {
    // Build our independent Rust cdylib bridge crate.
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let ws_root = manifest_dir.parent().unwrap().parent().unwrap();
    let status = Command::new("cargo")
        .current_dir(ws_root)
        .args(["build", "-p", "kurumi-discord-bridge"])
        .status()
        .unwrap();
    assert!(status.success(), "failed to build kurumi-discord-bridge");

    let lib_path = ws_root
        .join("target/debug/libkurumi_discord_bridge.so")
        .to_string_lossy()
        .replace('\\', "/");

    let p = Project::new("rust-bridge-v1");
    // Build a tiny C shared library that returns ABI version 99 to test mismatch rejection.
    let bad_c = p.0.join("bad_abi.c");
    let bad_so = p.0.join("libbad_abi.so");
    fs::write(
        &bad_c,
        r#"
#include <stdint.h>
uint32_t kr_bridge_abi_version(void) { return 99u; }
int32_t kr_bridge_call(const unsigned char *a, uint64_t b, int64_t c, int64_t d, uint64_t e,
                       const unsigned char *f, uint64_t g, int64_t *h, uint64_t *i,
                       unsigned char **j, uint64_t *k, unsigned char **l, uint64_t *m) {
    (void)a;(void)b;(void)c;(void)d;(void)e;(void)f;(void)g;(void)h;(void)i;(void)j;(void)k;(void)l;(void)m;
    return 0;
}
void kr_bridge_free_buf(unsigned char *p, uint64_t l) { (void)p;(void)l; }
"#,
    )
    .unwrap();
    let cc = Command::new("/usr/bin/cc")
        .args([
            "-shared",
            "-fPIC",
            bad_c.to_str().unwrap(),
            "-o",
            bad_so.to_str().unwrap(),
        ])
        .status()
        .unwrap();
    assert!(cc.success(), "failed to compile bad_abi.so");
    let bad_so_str = bad_so.to_string_lossy().replace('\\', "/");

    let source = format!(
        r#"import std.bridge.open
import std.bridge.close
import std.bridge.call_int
import std.bridge.call_float
import std.bridge.call_bool
import std.bridge.call_str
import std.bridge.call_bytes_hex

fn main() {{
    // 1. ABI version mismatch rejected cleanly
    if let Err(e) = open("{bad_so_str}") {{
        print(f"abi:{{e.code}}:{{e.message}}")
    }}

    // 2. Load real Rust cdylib and call typed functions
    let lib = expect(open("{lib_path}"), "open rust bridge failed")
    print(expect(call_int(lib, "add_i64", 0, 40, "2"), "add failed"))
    print(expect(call_float(lib, "mul_f64", 0, 2.5, "4.0"), "mul failed"))
    print(expect(call_bool(lib, "is_even", 0, 42, ""), "even failed"))
    print(expect(call_bool(lib, "is_even", 0, 7, ""), "odd failed"))
    print(expect(call_str(lib, "greet_utf8", 0, 7, "Kurumi"), "greet failed"))
    print(expect(call_bytes_hex(lib, "raw_bytes_demo", 0, 171, ""), "bytes failed"))

    // 3. Rust panic isolation (caught at FFI boundary, returned as Err)
    if let Err(e) = call_int(lib, "trigger_panic", 0, 0, "") {{
        print(f"panic:{{e.code}}:{{e.message}}")
    }}

    // 4. Opaque handle lifecycle + active-handle unload protection + double-close protection
    let h = expect(call_int(lib, "handle_create", 0, 10, ""), "create failed")
    print(expect(call_int(lib, "handle_add", h, 5, ""), "add failed"))
    // Unloading the bridge while a native handle is still live must be rejected safely.
    if let Err(e) = close(lib) {{
        print(f"active_unload:{{e.code}}:{{e.message}}")
    }}
    let _ = expect(call_int(lib, "handle_close", h, 0, ""), "close handle failed")
    if let Err(e) = call_int(lib, "handle_close", h, 0, "") {{
        print(f"double_close:{{e.message}}")
    }}

    // 5. Close bridge library and verify closed handle rejection + double-close rejection
    expect(close(lib), "close lib failed")
    if let Err(e) = close(lib) {{
        print(f"double_close_lib:{{e.code}}")
    }}
    if let Err(e) = call_int(lib, "is_even", 0, 2, "") {{
        print(f"closed_lib:{{e.code}}")
    }}
}}
"#
    );
    let expected = concat!(
        "abi:7:bridge ABI version mismatch\n",
        "42\n",
        "10\n",
        "true\n",
        "false\n",
        "Rust says hi to Kurumi (#7) 🦀\n",
        "deadbeefab\n",
        "panic:8:rust panic caught at bridge boundary\n",
        "15\n",
        "active_unload:5:cannot unload bridge while native handles or workers are active\n",
        "double_close:handle already closed or invalid\n",
        "double_close_lib:6\n",
        "closed_lib:6\n",
    );
    p.compare(&source, 0, expected.as_bytes(), "");
}

#[test]
fn discord_krm_mock_gateway_sdk_end_to_end() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let ws_root = manifest_dir.parent().unwrap().parent().unwrap();
    let status = Command::new("cargo")
        .current_dir(ws_root)
        .args(["build", "-p", "kurumi-discord-bridge"])
        .status()
        .unwrap();
    assert!(status.success(), "failed to build kurumi-discord-bridge");

    let lib_path = ws_root
        .join("target/debug/libkurumi_discord_bridge.so")
        .to_string_lossy()
        .replace('\\', "/");

    let p = Project::new("discord-krm-e2e");
    fs::copy(
        ws_root.join("examples/essentials/discord.krm"),
        p.0.join("discord.krm"),
    )
    .unwrap();
    fs::copy(
        ws_root.join("examples/essentials/35_discord_bot.krm"),
        p.0.join("bot.krm"),
    )
    .unwrap();

    let build = p.cli(&["build", "bot.krm"]);
    assert!(build.status.success(), "{build:?}");
    let out = Command::new(p.0.join("bot"))
        .arg(&lib_path)
        .env_remove("DISCORD_TOKEN")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    // A delayed consumer can see both high-priority events before the normal message.
    let stdout = String::from_utf8(out.stdout).unwrap();
    let mut lines: Vec<_> = stdout.lines().collect();
    assert_eq!(lines.len(), 6, "{stdout}");
    let message = lines
        .iter()
        .position(|line| *line == "[msg #general] Hello Kurumi!")
        .unwrap();
    assert!((1..=3).contains(&message));
    lines.remove(message);
    assert_eq!(
        lines,
        [
            "[ready] KurumiBot#0001",
            "[slash /ping] id=int-1001",
            "[reconnect] resumed-session-1",
            "[stats] slash=1 msgs=1 replies=1",
            "[shutdown] clean",
        ]
    );
}

#[test]
fn discord_modular_sdk_slash_components_and_dedup() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let ws_root = manifest_dir.parent().unwrap().parent().unwrap();
    let status = Command::new("cargo")
        .current_dir(ws_root)
        .args(["build", "-p", "kurumi-discord-bridge"])
        .status()
        .unwrap();
    assert!(status.success(), "failed to build kurumi-discord-bridge");

    let lib_path = ws_root
        .join("target/debug/libkurumi_discord_bridge.so")
        .to_string_lossy()
        .replace('\\', "/");

    let p = Project::new("discord-modular-sdk");
    fs::create_dir_all(p.0.join("discord")).unwrap();
    for f in ["types.krm", "events.krm", "client.krm"] {
        fs::copy(
            ws_root.join("examples/essentials/discord").join(f),
            p.0.join("discord").join(f),
        )
        .unwrap();
    }
    fs::copy(
        ws_root.join("examples/essentials/36_discord_live_bot.krm"),
        p.0.join("live_bot.krm"),
    )
    .unwrap();

    let build = p.cli(&["build", "live_bot.krm"]);
    assert!(build.status.success(), "{build:?}");
    let out = Command::new(p.0.join("live_bot"))
        .arg(&lib_path)
        .env_remove("DISCORD_LIVE")
        .env_remove("DISCORD_TOKEN")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let expected = concat!(
        "[sync] registered 6 guild slash commands\n",
        "[ready] KurumiBot id=999000111222333444 app=888000111222333444\n",
        "[/ping] -> Pong! (id=700000000000000001)\n",
        "[/echo] -> Hello Kurumi (ephemeral=true)\n",
        "[/avatar] -> deferred+edited for Niri\n",
        "[button] btn_pong by Niri\n",
        "[msg #222333444555666777] hi bot -> sent+edited+deleted mock-msg-1\n",
        "[member+] Melis (5002) in 111222333444555666\n",
        "[queue] mode=mock state=MOCK_CONNECTED queued=0 dropped_normal=0 dropped_high=0 dup_interactions=1\n",
        "[shutdown] clean\n",
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), expected);
}

#[test]
fn std_json_validation_escape_minify_and_typed_lookup() {
    let p = Project::new("std-json");
    let source = r#"import std.json.is_valid
import std.json.escape
import std.json.minify
import std.json.get_str
import std.json.get_int
import std.json.get_bool

fn main() {
    print(is_valid("{\"a\":1,\"b\":[true,false,null,\"hi\"]}"))
    print(is_valid("{\"bad\":}"))
    print(is_valid("123 trailing"))
    // Unpaired surrogate must be rejected
    print(is_valid("\"\\uD800\""))

    // Excessive nesting depth (>64) must be rejected cleanly
    var deep = "0"
    var i = 0
    while i < 70 {
        deep = f"[{deep}]"
        i += 1
    }
    print(is_valid(deep))

    print(escape("hi \"Kurumi\"\nçğıöşü"))
    let mini = expect(minify(" { \"k\" : [ 1 , 2 , true ] } "), "minify failed")
    print(mini)

    let doc = "{\"name\":\"caf\\u00e9 \\uD83E\\uDD80\",\"count\":-42,\"ok\":true,\"pi\":3.14}"
    print(expect(get_str(doc, "name"), "get_str failed"))
    print(expect(get_int(doc, "count"), "get_int failed"))
    print(expect(get_bool(doc, "ok"), "get_bool failed"))

    if let Err(e) = get_int(doc, "pi") {
        print(f"float_as_int:{e.code}")
    }
    if let Err(e) = get_str(doc, "missing") {
        print(f"missing:{e.code}")
    }
}
"#;
    let expected = concat!(
        "true\n",
        "false\n",
        "false\n",
        "false\n",
        "false\n",
        "\"hi \\\"Kurumi\\\"\\nçğıöşü\"\n",
        "{\"k\":[1,2,true]}\n",
        "café 🦀\n",
        "-42\n",
        "true\n",
        "float_as_int:4\n",
        "missing:2\n",
    );
    p.compare(source, 0, expected.as_bytes(), "");
}

#[test]
fn function_values_indirect_calls_structs_maps_and_generics() {
    let p = Project::new("fn-values");
    let source = r#"fn double(x: int) -> int {
    return x * 2
}

fn add(a: int, b: int) -> int {
    return a + b
}

fn mul(a: int, b: int) -> int {
    return a * b
}

fn apply(f: fn(int) -> int, x: int) -> int {
    return f(x)
}

fn pick(use_add: bool) -> fn(int, int) -> int {
    if use_add {
        return add
    }
    return mul
}

fn handle_ping(arg: str) -> str {
    return f"Pong! ({arg})"
}

fn handle_echo(arg: str) -> str {
    return f"Echo: {arg}"
}

struct Handler {
    name: str,
    run: fn(str) -> str,
}

fn transform<T, U>(f: fn(T) -> U, value: T) -> U {
    return f(value)
}

fn main() {
    let f: fn(int) -> int = double
    print(f(21))
    print(apply(double, 15))

    let op1 = pick(true)
    let op2 = pick(false)
    print(op1(6, 7))
    print(op2(6, 7))

    // Function values inside structs
    let h = Handler(name: "ping", run: handle_ping)
    let run_fn = h.run
    print(run_fn("v1"))

    // Function values inside Map<str, fn(str) -> str> (Discord command router pattern)
    var router: Map<str, fn(str) -> str> = Map()
    router.insert("ping", handle_ping)
    router.insert("echo", handle_echo)
    if let Some(cmd) = router.get("ping") {
        print(cmd("router"))
    }
    if let Some(cmd2) = router.get("echo") {
        print(cmd2("Kurumi"))
    }

    // Generic higher-order function with type inference
    print(transform(double, 50))
    print(transform(handle_echo, "generic"))
}
"#;
    let expected = concat!(
        "42\n",
        "30\n",
        "13\n",
        "42\n",
        "Pong! (v1)\n",
        "Pong! (router)\n",
        "Echo: Kurumi\n",
        "100\n",
        "Echo: generic\n",
    );
    p.compare(source, 0, expected.as_bytes(), "");

    // Negative test: mismatched function signature must be rejected at compile time.
    let bad = r#"fn takes_str(s: str) -> int { return s.len() }
fn apply(f: fn(int) -> int, x: int) -> int { return f(x) }
fn main() { print(apply(takes_str, 5)) }
"#;
    fs::write(p.0.join("bad_fn.krm"), bad).unwrap();
    let check = p.cli(&["check", "bad_fn.krm"]);
    assert!(!check.status.success(), "expected type mismatch error");
    assert!(
        String::from_utf8_lossy(&check.stderr).contains("K1001"),
        "{check:?}"
    );
}

#[test]
fn anonymous_functions_explicit_and_contextual_inference() {
    let p = Project::new("anon-fn");
    let source = r#"fn run_cb(cb: fn(str) -> str, text: str) -> str {
    return cb(text)
}

fn on_event(handler: fn(int)) {
    handler(7)
    handler(42)
}

fn main() {
    // Explicit anonymous function stored in a variable
    let square = fn(x: int) -> int {
        return x * x
    }
    print(square(9))

    // Contextual parameter & return type inference (Discord SDK callback ergonomics!)
    let msg = run_cb(fn(name) {
        return f"Hello, {name}!"
    }, "Kurumi")
    print(msg)

    // Unit-returning callback with inferred parameter type
    on_event(fn(n) {
        print(f"event:{n}")
    })
}
"#;
    let expected = "81\nHello, Kurumi!\nevent:7\nevent:42\n";
    p.compare(source, 0, expected.as_bytes(), "");
}

#[test]
fn discord_sdk_package_callbacks_builders_and_stateful_components() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let ws_root = manifest_dir.parent().unwrap().parent().unwrap();
    let status = Command::new("cargo")
        .current_dir(ws_root)
        .args(["build", "-p", "kurumi-discord-bridge"])
        .status()
        .unwrap();
    assert!(status.success(), "failed to build kurumi-discord-bridge");

    let lib_path = ws_root
        .join("target/debug/libkurumi_discord_bridge.so")
        .to_string_lossy()
        .replace('\\', "/");

    let p = Project::new("discord-pkg-bot");
    fs::create_dir_all(p.0.join("discord")).unwrap();
    fs::create_dir_all(p.0.join("commands")).unwrap();
    fs::create_dir_all(p.0.join("events")).unwrap();

    for f in ["models.krm", "builders.krm", "client.krm"] {
        fs::copy(
            ws_root.join("packages/discord/src/discord").join(f),
            p.0.join("discord").join(f),
        )
        .unwrap();
    }
    let ex = ws_root.join("packages/discord/examples/multi_file_bot");
    fs::copy(ex.join("index.krm"), p.0.join("index.krm")).unwrap();
    fs::copy(ex.join("commands/help.krm"), p.0.join("commands/help.krm")).unwrap();
    fs::copy(
        ex.join("commands/moderation.krm"),
        p.0.join("commands/moderation.krm"),
    )
    .unwrap();
    fs::copy(ex.join("events/ready.krm"), p.0.join("events/ready.krm")).unwrap();

    let build = p.cli(&["build", "index.krm"]);
    assert!(build.status.success(), "{build:?}");
    let out = Command::new(p.0.join("index"))
        .arg(&lib_path)
        .env_remove("DISCORD_LIVE")
        .env_remove("DISCORD_TOKEN")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let expected = concat!(
        "[sync] 3 commands\n",
        "[panel] mock-msg-1\n",
        "[mod] kick=1\n",
        "[state:deny] unauthorized_user\n",
        "[ready] ExampleBot online (id=999000111222333444, app=888000111222333444)\n",
        "[/ping] -> Kurumi: Pong! by Niri\n",
        "[/help] served Niri\n",
        "[/kick] target=5009 reason=spam\n",
        "[component] ticket_open by Niri (tier=vip)\n",
        "[msg #222333444555666777] hello sdk -> mock-msg-3\n",
        "[dispatched] 6\n",
        "[state:swept] 1\n",
        "[shutdown] clean\n",
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), expected);
}

#[test]
fn capturing_closures_escaping_nested_gc_and_immutable_rejection() {
    let p = Project::new("capturing-closures");
    let source = r#"fn plain_handler(arg: str) -> str {
    return f"plain:{arg}"
}

fn make_greeter(prefix: str, version: int) -> fn(str) -> str {
    let banner = f"[{prefix} v{version}]"
    return fn(who) {
        return f"{banner} Hello, {who}!"
    }
}

fn make_curried(a: int) -> fn(int) -> fn(int) -> int {
    return fn(b) {
        return fn(c) {
            return a * 100 + b * 10 + c
        }
    }
}

struct Route {
    name: str,
    run: fn(str) -> str,
}

fn main() {
    // 1. Escaping closure capturing GC-managed string + int
    let greet = make_greeter("Kurumi", 2)
    // Allocate many temporary strings to exercise GC while closure holds `banner`.
    var i = 0
    while i < 400 {
        let tmp = f"churn-{i}-payload"
        i += 1
    }
    print(greet("Niri"))

    // 2. Nested escaping closures (grandparent + parent captures)
    let f1 = make_curried(4)
    let f2 = f1(2)
    print(f2(7))

    // 3. Interop: plain function + capturing closure in same Map and Struct
    let tag = "BOT"
    var routes: Map<str, fn(str) -> str> = Map()
    routes.insert("plain", plain_handler)
    routes.insert("closure", fn(x) {
        return f"{tag}:{x}"
    })
    if let Some(r1) = routes.get("plain") {
        print(r1("ok"))
    }
    if let Some(r2) = routes.get("closure") {
        print(r2("Pong!"))
    }
    let route = Route(name: "greet", run: greet)
    let run_it = route.run
    print(run_it("Melis"))
}
"#;
    let expected = concat!(
        "[Kurumi v2] Hello, Niri!\n",
        "427\n",
        "plain:ok\n",
        "BOT:Pong!\n",
        "[Kurumi v2] Hello, Melis!\n",
    );
    p.compare(source, 0, expected.as_bytes(), "");

    // Captures cannot turn immutable bindings into mutable ones.
    let bad = r#"fn main() {
    let count = 0
    let f = fn() -> int {
        count += 1
        return count
    }
    print(f())
}
"#;
    fs::write(p.0.join("bad_mut_cap.krm"), bad).unwrap();
    let check = p.cli(&["check", "bad_mut_cap.krm"]);
    assert!(
        !check.status.success(),
        "expected immutable assignment error"
    );
    assert!(
        String::from_utf8_lossy(&check.stderr).contains("K1005"),
        "{check:?}"
    );
}

#[test]
fn cooperative_task_scheduler_timers_and_cancellation() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let ws_root = manifest_dir.parent().unwrap().parent().unwrap();
    let p = Project::new("coop-scheduler");
    fs::copy(
        ws_root.join("packages/async/src/task.krm"),
        p.0.join("task.krm"),
    )
    .unwrap();
    let main_src = r#"import task.Scheduler

fn main() {
    let sched = Scheduler.new(16)
    let slow_label = "task-slow-40ms"
    let fast_label = "task-fast-10ms"
    let cancel_label = "task-cancelled"

    let t1 = expect(sched.spawn_after(40, fn() {
        print(f"done:{slow_label}")
    }), "spawn t1")
    let t2 = expect(sched.spawn_after(10, fn() {
        print(f"done:{fast_label}")
    }), "spawn t2")
    let t3 = expect(sched.spawn_after(20, fn() {
        print(f"done:{cancel_label}")
    }), "spawn t3")

    print(f"cancelled:{sched.cancel(t3)}")
    let completed = sched.run_all()
    print(f"completed:{completed}")
}
"#;
    fs::write(p.0.join("main.krm"), main_src).unwrap();
    let build = p.cli(&["build", "main.krm"]);
    assert!(build.status.success(), "{build:?}");
    let out = Command::new(p.0.join("main")).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let expected = concat!(
        "cancelled:true\n",
        "done:task-fast-10ms\n",
        "done:task-slow-40ms\n",
        "completed:2\n",
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), expected);
}

#[test]
fn native_bytes_encoding_crypto_binary_fs_and_bridge_transfer() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let ws_root = manifest_dir.parent().unwrap().parent().unwrap();
    let status = Command::new("cargo")
        .current_dir(ws_root)
        .args(["build", "-p", "kurumi-discord-bridge"])
        .status()
        .unwrap();
    assert!(status.success(), "failed to build kurumi-discord-bridge");

    let lib_path = ws_root
        .join("target/debug/libkurumi_discord_bridge.so")
        .to_string_lossy()
        .replace('\\', "/");

    let p = Project::new("native-bytes");
    let bin_file = p.0.join("sample.bin").to_string_lossy().replace('\\', "/");
    let source = format!(
        r#"import std.bytes.empty
import std.bytes.from_list
import std.encoding.base64_encode
import std.encoding.base64_decode
import std.encoding.hex_encode
import std.encoding.hex_decode
import std.encoding.url_encode
import std.encoding.url_decode
import std.crypto.random.bytes as rand_bytes
import std.fs.read_bytes
import std.fs.write_bytes
import std.bridge.open
import std.bridge.close
import std.bridge.call_bytes

fn main() {{
    let e = empty()
    print(e.is_empty())
    print(e.len())

    let raw = expect(from_list([0, 255, 222, 173, 190, 239]), "from_list failed")
    print(raw.len())
    print(raw[0])
    print(raw[1])
    if let Some(v) = raw.get(2) {{
        print(v)
    }}
    if let None = raw.get(99) {{
        print("oob_none")
    }}

    let sliced = raw.slice(2, 6)
    print(hex_encode(sliced))
    let decoded_hex = expect(hex_decode("deadbeef"), "hex_decode failed")
    print(sliced == decoded_hex)

    // Invalid UTF-8 bytes must be rejected cleanly
    if let Err(err) = raw.to_utf8() {{
        print(f"bad_utf8:{{err.code}}")
    }}

    // Valid UTF-8 round-trip + concatenation
    let b1 = "Kurumi ".to_bytes()
    let b2 = "🦀".to_bytes()
    let joined = b1 + b2
    print(expect(joined.to_utf8(), "to_utf8 failed"))

    // Base64 encode/decode + strict rejection of bad padding/trailing bits
    let b64 = base64_encode(joined)
    print(b64)
    let back = expect(base64_decode(b64), "base64_decode failed")
    print(back == joined)
    if let Err(err) = base64_decode("AB==") {{
        print(f"bad_b64_bits:{{err.code}}")
    }}

    // URL encode/decode
    let enc = url_encode("hello world & ğü")
    print(enc)
    print(expect(url_decode(enc), "url_decode failed"))

    // OS getrandom -> native Bytes
    let rnd = expect(rand_bytes(16), "rand_bytes failed")
    print(rnd.len())

    // Binary file write & read round-trip (non-UTF-8 safe)
    expect(write_bytes("{bin_file}", raw), "write_bytes failed")
    let loaded = expect(read_bytes("{bin_file}"), "read_bytes failed")
    print(loaded == raw)

    // Direct Native Bridge -> Bytes transfer (zero hex overhead)
    let lib = expect(open("{lib_path}"), "open bridge failed")
    let from_rust = expect(call_bytes(lib, "raw_bytes_demo", 0, 171, ""), "call_bytes failed")
    print(hex_encode(from_rust))
    expect(close(lib), "close bridge failed")
}}
"#
    );
    let expected = concat!(
        "true\n",
        "0\n",
        "6\n",
        "0\n",
        "255\n",
        "222\n",
        "oob_none\n",
        "deadbeef\n",
        "true\n",
        "bad_utf8:4\n",
        "Kurumi 🦀\n",
        "S3VydW1pIPCfpoA=\n",
        "true\n",
        "bad_b64_bits:4\n",
        "hello%20world%20%26%20%C4%9F%C3%BC\n",
        "hello world & ğü\n",
        "16\n",
        "true\n",
        "deadbeefab\n",
    );
    p.compare(&source, 0, expected.as_bytes(), "");
}

#[test]
fn generic_closure_collection_utilities() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let ws_root = manifest_dir.parent().unwrap().parent().unwrap();
    let p = Project::new("iter-utils");
    fs::copy(
        ws_root.join("packages/collections/src/iter.krm"),
        p.0.join("iter.krm"),
    )
    .unwrap();
    let main_src = r#"import iter.map
import iter.filter
import iter.fold
import iter.find
import iter.any
import iter.all
import iter.count
import iter.take
import iter.skip
import iter.reverse

fn main() {
    let nums = [1, 2, 3, 4, 5, 6]
    let scale = 10
    let scaled = map(nums, fn(x: int) -> int { return x * scale })
    let evens = filter(nums, fn(x: int) -> bool { return x % 2 == 0 })
    let sum = fold(scaled, 0, fn(acc: int, x: int) -> int { return acc + x })
    print(sum)
    print(evens.len())
    print(count(nums, fn(x: int) -> bool { return x > 3 }))
    print(any(nums, fn(x: int) -> bool { return x == 5 }))
    print(all(evens, fn(x: int) -> bool { return x % 2 == 0 }))
    if let Some(found) = find(nums, fn(x: int) -> bool { return x * x == 16 }) {
        print(found)
    }

    let tag = "item"
    let labels = map(take(skip(reverse(nums), 1), 3), fn(n: int) -> str {
        return f"{tag}:{n}"
    })
    print(labels.join(","))
}
"#;
    fs::write(p.0.join("main.krm"), main_src).unwrap();
    let build = p.cli(&["build", "main.krm"]);
    assert!(build.status.success(), "{build:?}");
    let out = Command::new(p.0.join("main")).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let expected = concat!(
        "210\n",
        "3\n",
        "3\n",
        "true\n",
        "true\n",
        "4\n",
        "item:5,item:4,item:3\n",
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), expected);
}

#[test]
fn packages_http_sdk_localhost_get_post_and_binary_bytes() {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let ws_root = manifest_dir.parent().unwrap().parent().unwrap();
    let status = Command::new("cargo")
        .current_dir(ws_root)
        .args(["build", "-p", "kurumi-http-bridge"])
        .status()
        .unwrap();
    assert!(status.success(), "failed to build kurumi-http-bridge");

    let lib_path = ws_root
        .join("target/debug/libkurumi_http_bridge.so")
        .to_string_lossy()
        .replace('\\', "/");

    // Ephemeral localhost HTTP server (zero internet dependency).
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        for _ in 0..3 {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let mut buf = [0u8; 4096];
            let n = stream.read(&mut buf).unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]);
            let first_line = req.lines().next().unwrap_or("");
            if first_line.starts_with("GET /hello ") {
                let body = r#"{"msg":"hello from localhost"}"#;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes());
            } else if first_line.starts_with("POST /echo ") {
                let body = req.split("\r\n\r\n").nth(1).unwrap_or("");
                let resp = format!(
                    "HTTP/1.1 201 Created\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes());
            } else if first_line.starts_with("GET /bin ") {
                let raw: [u8; 4] = [0xDE, 0xAD, 0xBE, 0xEF];
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    raw.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(&raw);
            }
        }
    });

    let p = Project::new("http-sdk");
    fs::create_dir_all(p.0.join("http")).unwrap();
    fs::copy(
        ws_root.join("packages/http/src/http/client.krm"),
        p.0.join("http/client.krm"),
    )
    .unwrap();
    let main_src = format!(
        r#"import http.client.HttpClient
import std.encoding.hex_encode
import std.json.get_str

fn main() {{
    let client = expect(HttpClient.open("{lib_path}", 5000), "open http bridge")
    let r1 = expect(client.get("http://{addr}/hello"), "GET /hello failed")
    print(f"get:{{r1.status}}:{{expect(get_str(r1.body, "msg"), "json msg")}}")

    let r2 = expect(client.post_json("http://{addr}/echo", "{{\"ok\":\"kurumi\"}}"), "POST /echo failed")
    print(f"post:{{r2.status}}:{{expect(get_str(r2.body, "ok"), "json ok")}}")

    let bin = expect(client.get_bytes("http://{addr}/bin"), "GET /bin failed")
    print(f"bin:{{bin.len()}}:{{hex_encode(bin)}}")

    expect(client.close(), "close http bridge")
}}
"#
    );
    fs::write(p.0.join("main.krm"), main_src).unwrap();
    let build = p.cli(&["build", "main.krm"]);
    assert!(build.status.success(), "{build:?}");
    let out = Command::new(p.0.join("main")).output().unwrap();
    let _ = server.join();
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let expected = concat!(
        "get:200:hello from localhost\n",
        "post:201:kurumi\n",
        "bin:4:deadbeef\n",
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), expected);
}

#[test]
fn manifest_package_manager_init_add_lock_discord_and_http() {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let ws_root = manifest_dir.parent().unwrap().parent().unwrap();
    for pkg in ["kurumi-discord-bridge", "kurumi-http-bridge"] {
        let st = Command::new("cargo")
            .current_dir(ws_root)
            .args(["build", "-p", pkg])
            .status()
            .unwrap();
        assert!(st.success(), "failed to build {pkg}");
    }
    let discord_so = ws_root
        .join("target/debug/libkurumi_discord_bridge.so")
        .to_string_lossy()
        .replace('\\', "/");
    let http_so = ws_root
        .join("target/debug/libkurumi_http_bridge.so")
        .to_string_lossy()
        .replace('\\', "/");
    let discord_pkg = ws_root.join("packages/discord");
    let http_pkg = ws_root.join("packages/http");

    let p = Project::new("manifest-pkg-app");
    let app_dir = p.0.join("my-bot");

    // 1. kurumi init my-bot
    let init = p.cli(&["init", app_dir.to_str().unwrap()]);
    assert!(init.status.success(), "{init:?}");
    assert!(app_dir.join("kurumi.toml").is_file());
    assert!(app_dir.join("src/main.krm").is_file());

    // 2. kurumi add discord --path ... && kurumi add http --path ...
    for (name, path) in [("discord", &discord_pkg), ("http", &http_pkg)] {
        let add = Command::new(env!("CARGO_BIN_EXE_kurumi"))
            .current_dir(&app_dir)
            .args(["add", name, "--path", path.to_str().unwrap()])
            .output()
            .unwrap();
        assert!(add.status.success(), "{add:?}");
    }
    let lock = fs::read_to_string(app_dir.join("kurumi.lock")).unwrap();
    assert!(lock.contains("name = \"discord\""), "{lock}");
    assert!(lock.contains("name = \"http\""), "{lock}");
    assert!(lock.contains("sha256 = \""), "{lock}");
    assert!(lock.contains("native_abi = 1"), "{lock}");

    // 3. Localhost HTTP server for the manifest-based app
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut buf = [0u8; 2048];
            let _ = stream.read(&mut buf);
            let body = r#"{"status":"healthy"}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = stream.write_all(resp.as_bytes());
        }
    });

    // 4. Write src/main.krm importing BOTH discord and http purely via kurumi.toml!
    let main_src = format!(
        r#"import discord.client.Client
import http.client.HttpClient
import std.json.get_str

fn main() {{
    let http_client = expect(HttpClient.open("{http_so}", 5000), "http open")
    let resp = expect(http_client.get("http://{addr}/health"), "http get")
    let health = expect(get_str(resp.body, "status"), "json status")
    print(f"[http] {{resp.status}} {{health}}")
    expect(http_client.close(), "http close")

    let bot = expect(Client.connect_mock("{discord_so}"), "discord connect")
    bot.command("ping", "Ping via manifest", fn(ctx) {{
        let _ = expect(ctx.reply(f"Pong! ({{health}})"), "reply")
        print(f"[discord] /ping -> Pong! ({{health}})")
    }})
    let _ = expect(bot.inject_mock("INTERACTION_CMD|901|tok|ping|111|5001|Niri|"), "inject")
    let n = expect(bot.start_for(1), "dispatch")
    print(f"[discord] dispatched={{n}}")
    expect(bot.shutdown(), "shutdown")
}}
"#
    );
    fs::write(app_dir.join("src/main.krm"), main_src).unwrap();

    // 5. kurumi build (with NO file argument — reads entry from kurumi.toml!)
    let build = Command::new(env!("CARGO_BIN_EXE_kurumi"))
        .current_dir(&app_dir)
        .args(["build"])
        .output()
        .unwrap();
    assert!(build.status.success(), "{build:?}");

    let out = Command::new(app_dir.join("src/main")).output().unwrap();
    let _ = server.join();
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let expected = concat!(
        "[http] 200 healthy\n",
        "[discord] /ping -> Pong! (healthy)\n",
        "[discord] dispatched=1\n",
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), expected);
}

#[test]
fn const_expressions_cross_module_and_let_else_ergonomics() {
    let p = Project::new("const-let-else");
    fs::write(
        p.0.join("cfg.krm"),
        "pub const MAX_RETRIES: int = 3 + 2\npub const APP_NAME: str = \"Kurumi\" + \"/\" + \"Core\"\n",
    )
    .unwrap();
    let main_src = r#"import cfg.MAX_RETRIES
import cfg.APP_NAME

const FACTOR: int = MAX_RETRIES * 10
const RATIO: f64 = 1.5 * 2.0
const ENABLED: bool = !false && true

fn describe(opt: Option<str>, res: Result<int, str>) -> str {
    let Some(name) = opt else {
        return "missing-name"
    }
    let Ok(score) = res else {
        return f"{name}:err"
    }
    return f"{name}:{score}"
}

fn main() {
    print(f"{APP_NAME} retries={MAX_RETRIES} factor={FACTOR} ratio={RATIO} on={ENABLED}")
    print(describe(Some("Niri"), Ok(99)))
    print(describe(None, Ok(50)))
    print(describe(Some("Melis"), Err("timeout")))

    let items = [Some(10), Some(20), None, Some(30)]
    var sum = 0
    for item in items {
        let Some(v) = item else {
            break
        }
        sum += v
    }
    print(sum)
}
"#;
    fs::write(p.0.join("main.krm"), main_src).unwrap();
    let build = p.cli(&["build", "main.krm"]);
    assert!(build.status.success(), "{build:?}");
    let out = Command::new(p.0.join("main")).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let expected = concat!(
        "Kurumi/Core retries=5 factor=50 ratio=3 on=true\n",
        "Niri:99\n",
        "missing-name\n",
        "Melis:err\n",
        "30\n",
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), expected);

    // Negative: non-diverging let-else must fail with K1009.
    fs::write(
        p.0.join("bad_let_else.krm"),
        "fn main() {\n    let Some(x) = Some(1) else {\n        print(\"nope\")\n    }\n    print(x)\n}\n",
    )
    .unwrap();
    let bad1 = p.cli(&["check", "bad_let_else.krm"]);
    assert!(!bad1.status.success());
    assert!(String::from_utf8_lossy(&bad1.stderr).contains("K1009"));

    // Negative: runtime call in const must fail with K1001.
    fs::write(
        p.0.join("bad_const.krm"),
        "fn f() -> int { return 1 }\nconst X: int = f()\nfn main() { print(X) }\n",
    )
    .unwrap();
    let bad2 = p.cli(&["check", "bad_const.krm"]);
    assert!(!bad2.status.success());
    assert!(String::from_utf8_lossy(&bad2.stderr).contains("K1001"));
}

#[test]
fn recursive_json_value_stringify_mutation_and_gc_stress() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let ws_root = manifest_dir.parent().unwrap().parent().unwrap();
    let json_pkg = ws_root.join("packages/json");

    let p = Project::new("recursive-json");
    let app_dir = p.0.join("cfg-app");
    let init = p.cli(&["init", app_dir.to_str().unwrap()]);
    assert!(init.status.success(), "{init:?}");
    let add = Command::new(env!("CARGO_BIN_EXE_kurumi"))
        .current_dir(&app_dir)
        .args(["add", "json", "--path", json_pkg.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(add.status.success(), "{add:?}");

    let main_src = r#"import json.value.JsonValue
import json.value.array_empty
import json.value.arr_push
import json.value.as_int
import json.value.as_str
import json.value.obj_get
import json.value.obj_set
import json.value.object_empty
import json.value.stringify
import std.json.is_valid

fn main() {
    let root = object_empty()
    let _a = obj_set(root, "app", JsonValue.Str("Kurumi"))
    let _b = obj_set(root, "port", JsonValue.Int(8080))
    let _c = obj_set(root, "debug", JsonValue.Bool(false))

    let tags = array_empty()
    let _t1 = arr_push(tags, JsonValue.Str("native"))
    let _t2 = arr_push(tags, JsonValue.Str("gc"))
    let _t3 = arr_push(tags, JsonValue.Null)
    let _d = obj_set(root, "tags", tags)

    let nested = object_empty()
    let _n1 = obj_set(nested, "ratio", JsonValue.Float(1.5))
    let _e = obj_set(root, "meta", nested)

    let serialized = stringify(root)
    print(is_valid(serialized))

    let Some(app_v) = obj_get(root, "app") else { return }
    let Some(app_s) = as_str(app_v) else { return }
    let Some(port_v) = obj_get(root, "port") else { return }
    let Some(port_i) = as_int(port_v) else { return }
    print(f"cfg:{app_s}:{port_i}")
}
"#;
    fs::write(app_dir.join("src/main.krm"), main_src).unwrap();
    let build = Command::new(env!("CARGO_BIN_EXE_kurumi"))
        .current_dir(&app_dir)
        .args(["build"])
        .output()
        .unwrap();
    assert!(build.status.success(), "{build:?}");
    let out = Command::new(app_dir.join("src/main")).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "true\ncfg:Kurumi:8080\n"
    );
}

#[test]
fn native_compiler_async_await_concurrency_gc_and_cancellation() {
    let p = Project::new("async-await");
    let src = r#"import std.task.sleep
import std.task.yield_now

struct JobResult {
    label: str,
    value: int,
}

async fn delayed_job(ms: int, label: str, n: int) -> JobResult {
    let prefix = f"job-{label}"
    await sleep(ms)
    print(f"done:{prefix}")
    return JobResult(label: prefix, value: n * 2)
}

async fn gc_stress_worker(rounds: int, tag: str) -> str {
    var acc = tag
    var i = 0
    while i < rounds {
        var j = 0
        while j < 40 {
            let _tmp = f"garbage-{tag}-{i}-{j}-0123456789abcdef"
            j += 1
        }
        await yield_now()
        acc = f"{acc}."
        i += 1
    }
    return acc
}

async fn fallible_step(ok: bool) -> Result<int, str> {
    await yield_now()
    if !ok {
        return Err("async-err")
    }
    return Ok(40)
}

async fn fallible_caller(ok: bool) -> Result<int, str> {
    let v = (await fallible_step(ok))?
    return Ok(v + 2)
}

async fn main() {
    // 1. Real non-blocking concurrency: slow (90ms) launched & awaited first,
    // fast (15ms) must still complete and print first.
    let slow = delayed_job(90, "slow", 10)
    let fast = delayed_job(15, "fast", 5)
    let r_slow = await slow
    let r_fast = await fast
    print(f"res:{r_slow.label}={r_slow.value},{r_fast.label}={r_fast.value}")

    // 2. Concurrent GC stress across multiple yield_now() suspensions.
    let g1 = gc_stress_worker(4, "A")
    let g2 = gc_stress_worker(4, "B")
    let s1 = await g1
    let s2 = await g2
    print(f"gc:{s1}|{s2}")

    // 3. Result '?' propagation inside async fn.
    if let Ok(v) = await fallible_caller(true) {
        print(f"ok:{v}")
    }
    if let Err(e) = await fallible_caller(false) {
        print(f"err:{e}")
    }

    // 4. Cancellation.
    let victim = delayed_job(500, "victim", 1)
    print(f"cancel:{victim.cancel()}:{victim.is_done()}")
}
"#;
    fs::write(p.0.join("main.krm"), src).unwrap();
    let build = p.cli(&["build", "main.krm"]);
    assert!(build.status.success(), "{build:?}");
    let out = Command::new(p.0.join("main")).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let expected = concat!(
        "done:job-fast\n",
        "done:job-slow\n",
        "res:job-slow=20,job-fast=10\n",
        "gc:A....|B....\n",
        "ok:42\n",
        "err:async-err\n",
        "cancel:true:true\n",
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), expected);

    // 5. Awaiting a cancelled task fails cleanly at runtime without crashing.
    let cancel_src = r#"import std.task.sleep

async fn slow() -> int {
    await sleep(500)
    return 1
}

async fn main() {
    let t = slow()
    let _c = t.cancel()
    let _v = await t
}
"#;
    fs::write(p.0.join("cancel.krm"), cancel_src).unwrap();
    let build2 = p.cli(&["build", "cancel.krm"]);
    assert!(build2.status.success(), "{build2:?}");
    let out2 = Command::new(p.0.join("cancel")).output().unwrap();
    assert_ne!(out2.status.code(), Some(0), "{out2:?}");
    assert!(
        String::from_utf8_lossy(&out2.stderr).contains("awaited task was cancelled"),
        "stderr: {}",
        String::from_utf8_lossy(&out2.stderr)
    );

    // 6. Negative compile-time test: await outside async fn is rejected with K1001.
    let bad_src = r#"import std.task.sleep
fn main() {
    await sleep(1)
}
"#;
    fs::write(p.0.join("bad.krm"), bad_src).unwrap();
    let check_bad = p.cli(&["check", "bad.krm"]);
    assert!(!check_bad.status.success());
    assert!(
        String::from_utf8_lossy(&check_bad.stderr).contains("K1001"),
        "{check_bad:?}"
    );
}

#[test]
fn native_controlled_stack_exhaustion() {
    let p = Project::new("stack-exhaustion");
    // 1. Deep direct recursion
    let direct_src = r#"fn dive(n: int) -> int {
    return dive(n + 1)
}
fn main() {
    print(dive(0))
}
"#;
    // 2. Mutual recursion with aggregate return + large frame locals
    let mutual_src = r#"struct BigFrame {
    a: int, b: int, c: int, d: int,
    e: int, f: int, g: int, h: int,
    label: str,
}
fn ping(n: int) -> BigFrame {
    let local = BigFrame(a: n, b: n + 1, c: n + 2, d: n + 3, e: n + 4, f: n + 5, g: n + 6, h: n + 7, label: "p")
    return pong(local.a + 1)
}
fn pong(n: int) -> BigFrame {
    let local = BigFrame(a: n, b: n + 1, c: n + 2, d: n + 3, e: n + 4, f: n + 5, g: n + 6, h: n + 7, label: "q")
    return ping(local.b)
}
fn main() {
    let r = ping(0)
    print(r.label)
}
"#;
    // 3. Generic + closure recursion
    let generic_src = r#"fn gen_dive<T>(v: T, n: int, cb: fn(int) -> int) -> T {
    if n < 0 {
        return v
    }
    return gen_dive<T>(v, cb(n), cb)
}
fn main() {
    let step = 1
    let inc = fn(x: int) -> int {
        return x + step
    }
    print(gen_dive<str>("ok", 0, inc))
}
"#;
    for (name, src) in [
        ("direct", direct_src),
        ("mutual", mutual_src),
        ("generic", generic_src),
    ] {
        let file = format!("{name}.krm");
        fs::write(p.0.join(&file), src).unwrap();
        let build = p.cli(&["build", &file]);
        assert!(build.status.success(), "{name}: {build:?}");
        let out = Command::new(p.0.join(name)).output().unwrap();
        // Must exit cleanly via controlled runtime error (NO SIGSEGV / signal termination!).
        assert!(
            out.status.code().is_some(),
            "{name} terminated by signal instead of controlled stack overflow: {out:?}"
        );
        assert_ne!(out.status.code(), Some(0), "{name}: {out:?}");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("stack overflow: call stack limit exceeded"),
            "{name} stderr: {stderr}"
        );
    }

    // 4. Low stack limit (512 KiB via ulimit -s) must still fail cleanly with zero SIGSEGV.
    let bin = p.0.join("direct");
    let low_stk = Command::new("sh")
        .args(["-c", &format!("ulimit -s 512 && '{}'", bin.display())])
        .output()
        .unwrap();
    assert!(
        low_stk.status.code().is_some(),
        "low-stack terminated by signal: {low_stk:?}"
    );
    assert_ne!(low_stk.status.code(), Some(0));
    assert!(
        String::from_utf8_lossy(&low_stk.stderr)
            .contains("stack overflow: call stack limit exceeded"),
        "low-stack stderr: {}",
        String::from_utf8_lossy(&low_stk.stderr)
    );
}

#[test]
fn native_linked_gc_heap_asan_ubsan_clean() {
    let p = Project::new("asan-gc-heap");
    let src = r#"import std.task.yield_now
import std.bytes.from_str
import std.encoding.base64_encode

async fn worker(prefix: str, count: int) -> str {
    var m: Map<str, int> = Map()
    var i = 0
    while i < count {
        m.insert(f"{prefix}-{i}", i)
        i += 1
    }
    await yield_now()
    let b = from_str(f"{prefix}:{m.len()}")
    return base64_encode(b)
}

async fn main() {
    let tag = "asan"
    let make_cb = fn(suffix: str) -> fn() -> str {
        return fn() -> str {
            return f"{tag}-{suffix}"
        }
    }
    let cb = make_cb("ok")
    let t1 = worker("alpha", 64)
    let t2 = worker("beta", 64)
    let r1 = await t1
    let r2 = await t2
    print(f"{cb()}:{r1}:{r2}")
}
"#;
    fs::write(p.0.join("main.krm"), src).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_kurumi"))
        .current_dir(&p.0)
        .env("KURUMI_SANITIZE", "1")
        .args(["run", "main.krm"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "asan-ok:YWxwaGE6NjQ=:YmV0YTo2NA==\n"
    );
}

#[test]
fn native_recursive_json_parse_pretty_unicode_and_cycle_guard() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let ws_root = manifest_dir.parent().unwrap().parent().unwrap();
    let json_pkg = ws_root.join("packages/json");
    let p = Project::new("json-full-parser");
    let app_dir = p.0.join("app");

    let init = Command::new(env!("CARGO_BIN_EXE_kurumi"))
        .args(["init", app_dir.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(init.status.success(), "{init:?}");
    let add = Command::new(env!("CARGO_BIN_EXE_kurumi"))
        .current_dir(&app_dir)
        .args(["add", "json", "--path", json_pkg.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(add.status.success(), "{add:?}");

    let main_src = r#"import json.value.JsonValue
import json.value.array_empty
import json.value.arr_push
import json.value.as_bool
import json.value.as_float
import json.value.as_int
import json.value.as_str
import json.value.get_path
import json.value.parse
import json.value.pretty
import json.value.stringify_checked

fn main() {
    let raw = "{\"name\":\"Kurumi \\uD83E\\uDD80\",\"id\":9007199254740993,\"nested\":{\"ok\":true,\"ratio\":2.5,\"dup\":1,\"dup\":2},\"arr\":[10,null,\"hi\\n\"]}"
    let parsed = expect(parse(raw), "valid JSON failed")
    let Some(name_v) = get_path(parsed, ["name"]) else { return }
    let Some(name_s) = as_str(name_v) else { return }
    let Some(id_v) = get_path(parsed, ["id"]) else { return }
    let Some(id_n) = as_int(id_v) else { return }
    let Some(ok_v) = get_path(parsed, ["nested", "ok"]) else { return }
    let Some(ok_b) = as_bool(ok_v) else { return }
    let Some(ratio_v) = get_path(parsed, ["nested", "ratio"]) else { return }
    let Some(ratio_f) = as_float(ratio_v) else { return }
    let Some(dup_v) = get_path(parsed, ["nested", "dup"]) else { return }
    let Some(dup_n) = as_int(dup_v) else { return }
    print(f"parsed:{name_s}:{id_n}:{ok_b}:{ratio_f}:{dup_n}")

    // Round-trip via pretty() -> parse()
    let pretty_s = expect(pretty(parsed, 2), "pretty failed")
    let reparsed = expect(parse(pretty_s), "reparse pretty failed")
    let Some(re_id) = get_path(reparsed, ["id"]) else { return }
    if let Some(n2) = as_int(re_id) {
        print(f"roundtrip:{n2}")
    }

    // Invalid JSON with line/col error
    if let Err(err) = parse("{\n  \"a\": 01\n}") {
        print(f"bad_num:L{err.line}:C{err.col}")
    }
    if let Err(err) = parse("\"\\uD800\"") {
        print(f"bad_surrogate:{err.line}")
    }

    // Cyclic JsonValue must be stopped cleanly by stringify_checked depth guard
    let cyc = array_empty()
    let _p = arr_push(cyc, cyc)
    if let Err(err) = stringify_checked(cyc) {
        let has64 = err.message.contains("64")
        print(f"cycle_guard:{has64}")
    }
}
"#;
    fs::write(app_dir.join("src/main.krm"), main_src).unwrap();
    let build = Command::new(env!("CARGO_BIN_EXE_kurumi"))
        .current_dir(&app_dir)
        .args(["build"])
        .output()
        .unwrap();
    assert!(build.status.success(), "{build:?}");
    let out = Command::new(app_dir.join("src/main")).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let expected = concat!(
        "parsed:Kurumi 🦀:9007199254740993:true:2.5:2\n",
        "roundtrip:9007199254740993\n",
        "bad_num:L2:C9\n",
        "bad_surrogate:1\n",
        "cycle_guard:true\n",
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), expected);
}

#[test]
fn cli_package_manager_tree_remove_clean_test_and_json_diagnostics() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let ws_root = manifest_dir.parent().unwrap().parent().unwrap();
    let json_pkg = ws_root.join("packages/json");
    let p = Project::new("pkg-cli-full");
    let app_dir = p.0.join("app");
    let kurumi = env!("CARGO_BIN_EXE_kurumi");

    assert!(
        Command::new(kurumi)
            .args(["init", app_dir.to_str().unwrap()])
            .status()
            .unwrap()
            .success()
    );
    assert!(
        Command::new(kurumi)
            .current_dir(&app_dir)
            .args(["add", "json", "--path", json_pkg.to_str().unwrap()])
            .status()
            .unwrap()
            .success()
    );

    // kurumi tree
    let tree = Command::new(kurumi)
        .current_dir(&app_dir)
        .args(["tree"])
        .output()
        .unwrap();
    assert!(tree.status.success(), "{tree:?}");
    let tree_out = String::from_utf8_lossy(&tree.stdout);
    assert!(tree_out.contains("json v0.1.0"), "{tree_out}");

    // kurumi build + kurumi clean
    assert!(
        Command::new(kurumi)
            .current_dir(&app_dir)
            .args(["build"])
            .status()
            .unwrap()
            .success()
    );
    assert!(app_dir.join("src/main").is_file());
    let clean = Command::new(kurumi)
        .current_dir(&app_dir)
        .args(["clean"])
        .output()
        .unwrap();
    assert!(clean.status.success(), "{clean:?}");
    assert!(!app_dir.join("src/main").exists());

    // kurumi test discovery
    fs::create_dir_all(app_dir.join("tests")).unwrap();
    fs::write(
        app_dir.join("tests/math_test.krm"),
        "fn main() {\n    if 2 + 2 != 4 {\n        let _ = expect(int(\"bad\"), \"math\")\n    }\n}\n",
    )
    .unwrap();
    let test_run = Command::new(kurumi)
        .current_dir(&app_dir)
        .args(["test"])
        .output()
        .unwrap();
    assert!(test_run.status.success(), "{test_run:?}");
    assert!(
        String::from_utf8_lossy(&test_run.stdout).contains("1 passed; 0 failed"),
        "{test_run:?}"
    );

    // kurumi remove
    let rem = Command::new(kurumi)
        .current_dir(&app_dir)
        .args(["remove", "json"])
        .output()
        .unwrap();
    assert!(rem.status.success(), "{rem:?}");
    let lock = fs::read_to_string(app_dir.join("kurumi.lock")).unwrap();
    assert!(!lock.contains("name = \"json\""), "{lock}");

    // kurumi check --format=json
    let bad = app_dir.join("bad.krm");
    fs::write(&bad, "fn main() {\n    let x: int = \"oops\"\n}\n").unwrap();
    let diag = Command::new(kurumi)
        .current_dir(&app_dir)
        .args(["check", "--format=json", "bad.krm"])
        .output()
        .unwrap();
    assert_eq!(diag.status.code(), Some(1));
    let diag_json = String::from_utf8_lossy(&diag.stdout);
    assert!(
        diag_json.contains("\"code\":\"K1001\"") && diag_json.contains("\"line\":2"),
        "{diag_json}"
    );
}

#[test]
fn native_kurumi_http_rest_server_end_to_end() {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpStream;
    use std::process::Stdio;

    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let ws_root = manifest_dir.parent().unwrap().parent().unwrap();
    let status = Command::new("cargo")
        .current_dir(ws_root)
        .args(["build", "-p", "kurumi-http-bridge"])
        .status()
        .unwrap();
    assert!(status.success(), "failed to build kurumi-http-bridge");

    let lib_path = ws_root
        .join("target/debug/libkurumi_http_bridge.so")
        .to_string_lossy()
        .replace('\\', "/");
    let http_pkg = ws_root.join("packages/http");
    let p = Project::new("kurumi-http-server");
    let app_dir = p.0.join("api");
    let kurumi = env!("CARGO_BIN_EXE_kurumi");

    assert!(
        Command::new(kurumi)
            .args(["init", app_dir.to_str().unwrap()])
            .status()
            .unwrap()
            .success()
    );
    assert!(
        Command::new(kurumi)
            .current_dir(&app_dir)
            .args(["add", "http", "--path", http_pkg.to_str().unwrap()])
            .status()
            .unwrap()
            .success()
    );

    let main_src = format!(
        r#"import http.server.HttpRequest
import http.server.HttpResponse
import http.server.HttpServer

fn main() {{
    let prefix = "kurumi-api"
    let srv = expect(HttpServer.bind("{lib_path}", 0), "bind failed")

    srv.get("/users/:id", fn(req: HttpRequest) -> HttpResponse {{
        let uid = unwrap_or(req.params.get("id"), "unknown")
        return HttpResponse.json(200, f"{{{{\"service\":\"{{prefix}}\",\"user\":\"{{uid}}\",\"q\":\"{{req.query}}\"}}}}")
    }})

    srv.before(fn(req: HttpRequest) -> Option<HttpResponse> {{
        if req.path == "/blocked" {{ return Some(HttpResponse.text(403, "blocked")) }}
        return None
    }})
    srv.put("/record", fn(req: HttpRequest) -> HttpResponse {{
        return HttpResponse.text(200, unwrap_or(req.header("X-Name"), "missing"))
    }})
    srv.patch("/record", fn(req: HttpRequest) -> HttpResponse {{
        return HttpResponse.text(200, unwrap_or(req.query_param("name"), "missing"))
    }})
    srv.delete("/record", fn(req: HttpRequest) -> HttpResponse {{
        return HttpResponse.text(200, "removed")
    }})
    srv.post("/echo", fn(req: HttpRequest) -> HttpResponse {{
        return HttpResponse.text(201, f"echo:{{req.body}}")
    }})

    print(f"PORT:{{srv.port}}")
    expect(flush(), "flush failed")

    var served = 0
    while served < 7 {{
        let got = expect(srv.serve_once(5000), "serve_once failed")
        if got {{
            served += 1
        }}
    }}
    expect(srv.close(), "close failed")
    print("SHUTDOWN:ok")
}}
"#
    );
    fs::write(app_dir.join("src/main.krm"), main_src).unwrap();
    let build = Command::new(kurumi)
        .current_dir(&app_dir)
        .args(["build"])
        .output()
        .unwrap();
    assert!(build.status.success(), "{build:?}");

    let mut child = Command::new(app_dir.join("src/main"))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut port_line = String::new();
    reader.read_line(&mut port_line).unwrap();
    let port: u16 = port_line
        .trim()
        .strip_prefix("PORT:")
        .expect("missing PORT line")
        .parse()
        .unwrap();

    let send_raw = |req: &str| -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.write_all(req.as_bytes()).unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        out
    };

    // 1. GET /users/42?role=admin -> Kurumi closure route with path param + query + captured prefix
    let r1 = send_raw("GET /users/42?role=admin HTTP/1.1\r\nHost: localhost\r\n\r\n");
    assert!(r1.contains("200 OK"), "{r1}");
    assert!(
        r1.contains("{\"service\":\"kurumi-api\",\"user\":\"42\",\"q\":\"role=admin\"}"),
        "{r1}"
    );

    // 2. POST /echo
    let r2 = send_raw("POST /echo HTTP/1.1\r\nHost: localhost\r\nContent-Length: 5\r\n\r\nhello");
    assert!(r2.contains("201 Created"), "{r2}");
    assert!(r2.contains("echo:hello"), "{r2}");

    let put = send_raw("PUT /record HTTP/1.1\r\nHost: localhost\r\nx-name: Jane\r\n\r\n");
    assert!(put.ends_with("Jane"), "{put}");
    let patch = send_raw("PATCH /record?name=Te%2Bst+value HTTP/1.1\r\nHost: localhost\r\n\r\n");
    assert!(patch.ends_with("Te+st value"), "{patch}");
    let delete = send_raw("DELETE /record HTTP/1.1\r\nHost: localhost\r\n\r\n");
    assert!(delete.ends_with("removed"), "{delete}");
    let blocked = send_raw("GET /blocked HTTP/1.1\r\nHost: localhost\r\n\r\n");
    assert!(
        blocked.contains("403 ") && blocked.ends_with("blocked"),
        "{blocked}"
    );
    let too_large =
        send_raw("POST /echo HTTP/1.1\r\nHost: localhost\r\nContent-Length: 1048577\r\n\r\n");
    assert!(too_large.contains("413 "), "{too_large}");
    // 3. Unknown route -> 404 Not Found
    let r3 = send_raw("GET /missing HTTP/1.1\r\nHost: localhost\r\n\r\n");
    assert!(r3.contains("404 Not Found"), "{r3}");

    let mut shutdown_line = String::new();
    reader.read_line(&mut shutdown_line).unwrap();
    assert_eq!(shutdown_line.trim(), "SHUTDOWN:ok");
    let exit = child.wait().unwrap();
    assert_eq!(exit.code(), Some(0));
}

#[test]
fn native_sqlite_parameterized_student_records_app() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let ws_root = manifest_dir.parent().unwrap().parent().unwrap();
    let status = Command::new("cargo")
        .current_dir(ws_root)
        .args(["build", "-p", "kurumi-sqlite-bridge"])
        .status()
        .unwrap();
    assert!(status.success(), "failed to build kurumi-sqlite-bridge");

    let lib_path = ws_root
        .join("target/debug/libkurumi_sqlite_bridge.so")
        .to_string_lossy()
        .replace('\\', "/");
    let sqlite_pkg = ws_root.join("packages/sqlite");
    let json_pkg = ws_root.join("packages/json");
    let p = Project::new("sqlite-students");
    let app_dir = p.0.join("students");
    let db_path = p.0.join("records.db").to_string_lossy().replace('\\', "/");
    let kurumi = env!("CARGO_BIN_EXE_kurumi");

    assert!(
        Command::new(kurumi)
            .args(["init", app_dir.to_str().unwrap()])
            .status()
            .unwrap()
            .success()
    );
    assert!(
        Command::new(kurumi)
            .current_dir(&app_dir)
            .args(["add", "sqlite", "--path", sqlite_pkg.to_str().unwrap()])
            .status()
            .unwrap()
            .success()
    );
    assert!(
        Command::new(kurumi)
            .current_dir(&app_dir)
            .args(["add", "json", "--path", json_pkg.to_str().unwrap()])
            .status()
            .unwrap()
            .success()
    );

    let main_src = format!(
        r#"import sqlite.db.Database
import json.value.as_array
import json.value.as_int
import json.value.as_str
import json.value.obj_get
import json.value.parse

fn main() {{
    let db = expect(Database.open("{lib_path}", "{db_path}"), "open db")
    let _c = expect(db.exec("CREATE TABLE students (id INTEGER PRIMARY KEY, name TEXT NOT NULL, score INTEGER NOT NULL)", "[]"), "create table")

    let _i1 = expect(db.exec("INSERT INTO students (name, score) VALUES (?, ?)", "[\"Niri\", 95]"), "insert 1")
    // Parameterized binding neutralizes SQL injection payload completely:
    let _i2 = expect(db.exec("INSERT INTO students (name, score) VALUES (?, ?)", "[\"Bobby'); DROP TABLE students;--\", 88]"), "insert 2")

    // Transaction rollback test
    let _b = expect(db.begin(), "begin")
    let _i3 = expect(db.exec("INSERT INTO students (name, score) VALUES (?, ?)", "[\"Ghost\", 10]"), "insert 3")
    let _rb = expect(db.rollback(), "rollback")

    let rows_json = expect(db.query_json("SELECT name, score FROM students WHERE score >= ? ORDER BY score DESC", "[80]"), "select")
    let parsed = expect(parse(rows_json), "parse rows")
    let Some(rows) = as_array(parsed) else {{ return }}
    print(f"count:{{rows.len()}}")
    for row in rows {{
        let Some(nv) = obj_get(row, "name") else {{ continue }}
        let Some(sv) = obj_get(row, "score") else {{ continue }}
        let Some(name) = as_str(nv) else {{ continue }}
        let Some(score) = as_int(sv) else {{ continue }}
        print(f"row:{{name}}={{score}}")
    }}
    expect(db.close(), "close db")
}}
"#
    );
    fs::write(app_dir.join("src/main.krm"), main_src).unwrap();
    let build = Command::new(kurumi)
        .current_dir(&app_dir)
        .args(["build"])
        .output()
        .unwrap();
    assert!(build.status.success(), "{build:?}");
    let out = Command::new(app_dir.join("src/main")).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let expected = concat!(
        "count:2\n",
        "row:Niri=95\n",
        "row:Bobby'); DROP TABLE students;--=88\n",
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), expected);
}

#[test]
fn native_expression_based_if_else() {
    let p = Project::new("if-expr");
    let src = r#"fn grade(score: int) -> str {
    return if score >= 90 { "A" } else if score >= 80 { "B" } else { "C" }
}

fn main() {
    let a = if 10 > 3 { 100 } else { 200 }
    let b = if false { 1 } else { 2 }
    print(f"{a}:{b}:{grade(95)}:{grade(85)}:{grade(50)}")
}
"#;
    fs::write(p.0.join("main.krm"), src).unwrap();
    let out = p.cli(&["run", "main.krm"]);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert_eq!(String::from_utf8_lossy(&out.stdout), "100:2:A:B:C\n");
}

#[test]
fn native_async_awaited_task_yields_to_its_sibling_before_resuming() {
    let p = Project::new("async-turn");
    p.compare(
        r#"import std.task.yield_now

async fn first() {
    print("first")
    await yield_now()
    print("resumed")
}

async fn sibling() {
    print("sibling")
}

async fn main() {
    let a = first()
    let b = sibling()
    await a
    await b
}
"#,
        0,
        b"first\nsibling\nresumed\n",
        "",
    );
}

#[test]
fn native_async_leaf_tasks_progress_and_complete_when_unawaited() {
    let p = Project::new("async-leaf");
    p.compare(
        r#"import std.task.sleep
import std.task.yield_now

async fn main() {
    let timer = sleep(10)
    let yielder = yield_now()
    print(f"{timer.is_done()}:{yielder.is_done()}")
    await sleep(40)
    print(f"{timer.is_done()}:{yielder.is_done()}")
    await timer
    await yielder
    let cancelled = sleep(1000)
    print(f"{cancelled.cancel()}:{cancelled.is_done()}")
    print("awaited")
}
"#,
        0,
        b"false:false\ntrue:true\ntrue:true\nawaited\n",
        "",
    );
}

#[test]
fn generic_async_preserves_specialized_frames_and_caller_context() {
    let p = Project::new("generic-async");
    p.compare(
        r#"import std.task.yield_now

async fn later<T>(value: T) -> T {
    await yield_now()
    return value
}

async fn relay<T>(value: T) -> T {
    return await later(value)
}

fn launch<T>(value: T) -> Task<T> {
    return relay(value)
}

async fn main() {
    let a = launch("managed")
    let b = relay(42)
    print(await a)
    print(await b)
    let pair = await later((7, "tuple"))
    let (x, y) = pair
    print(f"{x}:{y}")
}
"#,
        0,
        b"managed\n42\n7:tuple\n",
        "",
    );

    fs::write(
        p.0.join("invalid.krm"),
        r#"import std.task.yield_now

fn invalid<T>(value: T) -> T {
    await yield_now()
    return value
}

async fn main() {
    print(invalid(42))
}
"#,
    )
    .unwrap();
    let bad = p.cli(&["check", "invalid.krm"]);
    assert!(!bad.status.success());
    assert!(
        String::from_utf8_lossy(&bad.stderr).contains("only allowed inside an 'async fn'"),
        "{bad:?}"
    );
}

#[test]
fn match_guards_bind_payloads_in_order_and_require_fallbacks() {
    let p = Project::new("match-guards");
    let source = r#"enum Event {
    Text(str, int),
    Quit,
}

fn describe(e: Event) -> str {
    return match e {
        Event.Text(s, n) if n > 1 => s,
        _ if false => "never",
        Event.Text(s, n) if s == "stop" => "late",
        _ => "fallback",
    }
}

fn classify(x: Option<int>) -> int {
    return match x {
        Some(_) if false => 100,
        Some(n) if n > 10 => 10,
        None => -1,
        Some(n) if n < 0 => 0,
        Some(n) => n,
    }
}

fn read(x: Result<str, int>) -> str {
    return match x {
        Ok(s) if !s.is_empty() => s,
        Err(n) if n == 0 => "empty",
        Ok(s) => "blank",
        Err(n) => "error",
    }
}

fn main() {
    print(describe(Event.Text("stop", 2)))
    print(describe(Event.Text("stop", 1)))
    print(describe(Event.Quit))
    print(classify(Some(7)))
    print(classify(Some(-3)))
    print(classify(None))
    print(read(Ok("")))
    print(read(Err(0)))
}
"#;
    p.compare(
        source,
        0,
        b"stop\nlate\nfallback\n7\n0\n-1\nblank\nempty\n",
        "",
    );
    fs::write(p.0.join("guard.krm"), source).unwrap();
    assert!(p.cli(&["fmt", "guard.krm"]).status.success());
    assert!(p.cli(&["fmt", "--check", "guard.krm"]).status.success());
    for (arm, message) in [
        ("Some(n) if n > 0 => n, None => 0", "K1105"),
        ("Some(n) if n => n, Some(k) => k, None => 0", "K1001"),
        ("Some(n) => n, Some(k) if k > 0 => k, None => 0", "K1105"),
    ] {
        fs::write(p.0.join("bad.krm"), format!("fn bad(x: Option<int>) -> int {{\n    return match x {{ {arm} }}\n}}\nfn main() {{}}\n")).unwrap();
        let out = p.cli(&["check", "bad.krm"]);
        assert!(
            !out.status.success() && String::from_utf8_lossy(&out.stderr).contains(message),
            "{out:?}"
        );
    }
}

#[test]
fn generic_nominal_results_inference_and_interpolation() {
    let p = Project::new("generic-nominal");
    p.compare(
        r#"struct Envelope<T> { payload: Box<T> }
struct Box<T> { value: T }
enum Outcome<T> { Value(T), Missing }

fn wrap<T>(v: T) -> Box<T> {
    return Box(value: v)
}

fn label<T>(box: Box<T>, pair: (T, str)) -> str {
    let (first, suffix) = pair
    return f"{box.value}:{first}:{suffix}"
}

fn unwrap<T>(box: Envelope<T>) -> T {
    return box.payload.value
}

fn absent<T>() -> Option<T> {
    return None
}

fn extract<T>(x: Outcome<T>, fallback: T) -> T {
    return match x {
        Outcome.Value(value) => value,
        Outcome.Missing => fallback,
    }
}

fn main() {
    let n = wrap(42)
    let s = wrap("text")
    print(label(n, (7, "int")))
    print(label(s, ("value", "str")))
    let nested: Envelope<str> = Envelope(payload: s)
    print(unwrap(nested))
    let empty: Option<int> = absent()
    print(unwrap_or(empty, 8))
    let e: Outcome<str> = Outcome.Value("yes")
    print(extract(e, "no"))
}
"#,
        0,
        b"42:7:int\ntext:value:str\ntext\n8\nyes\n",
        "",
    );
}

#[test]
fn structural_protocols_check_even_unused_requirements() {
    let p = Project::new("protocols");
    let src = r#"trait Named {
    fn label(self, prefix: str) -> str
}
protocol Rated {
    fn score(self) -> int
}
struct Item { name: str }
impl Item {
    fn label(self, prefix: str) -> str { return f"{prefix}:{self.name}" }
    fn score(self) -> int { return 7 }
}
fn describe<T: Named + Rated>(item: T) -> str {
    return item.label("item")
}
fn main() {
    print(describe(Item(name: "tea")))
}
"#;
    p.compare(src, 0, b"item:tea\n", "");
    fs::write(p.0.join("protocol.krm"), src).unwrap();
    assert!(p.cli(&["fmt", "protocol.krm"]).status.success());
    assert!(p.cli(&["check", "protocol.krm"]).status.success());
    for bad in [
        "fn other(self) -> int { return 7 }",
        "fn score(self) -> str { return \"7\" }",
        "fn score() -> int { return 7 }",
    ] {
        fs::write(
            p.0.join("invalid.krm"),
            src.replace("fn score(self) -> int { return 7 }", bad),
        )
        .unwrap();
        let out = p.cli(&["check", "invalid.krm"]);
        assert!(
            !out.status.success() && String::from_utf8_lossy(&out.stderr).contains("Rated"),
            "{out:?}"
        );
    }
}

#[test]
fn fixed_arrays_check_length_preserve_gc_and_reject_resize() {
    let p = Project::new("fixed-arrays");
    let source = r#"fn first<T>(items: Array<T, 2>) -> T {
    return items[0]
}

fn words() -> Array<str, 2> {
    return ["a", "b"]
}

fn main() {
    var items = words()
    items[0] = "hello"
    print(first([4, 5]))
    print(first(items))
    print(items.join(":"))
    print(unwrap_or(items.get(2), "missing"))
    let empty: Array<int, 0> = []
    print(empty.is_empty())
    let pairs: Array<(int, str), 2> = [(1, "x"), (2, "y")]
    for pair in pairs {
        let (n, text) = pair
        print(f"{n}:{text}")
    }
    let matrix: Array<Array<int, 2>, 2> = [[1, 2], [3, 4]]
    print(matrix[1][0])
}
"#;
    p.compare(
        source,
        0,
        b"4\nhello\nhello:b\nmissing\ntrue\n1:x\n2:y\n3\n",
        "",
    );
    for stmt in [
        "let a: Array<int, 1> = [1, 2]",
        "var a: Array<int, 1> = [1]\n    a.push(2)",
        "let a: Array<int, 1> = [1]\n    let b: List<int> = a",
        "let a: Array<int, -1> = []",
    ] {
        fs::write(
            p.0.join("invalid.krm"),
            format!("fn main() {{\n    {stmt}\n}}\n"),
        )
        .unwrap();
        let out = p.cli(&["check", "invalid.krm"]);
        assert_eq!(out.status.code(), Some(1), "{out:?}");
    }
}

#[test]
fn async_lambda_captures_survive_suspension_and_specialization() {
    let p = Project::new("async-lambda");
    p.compare(
        r#"import std.task.yield_now

fn factory<T>(init: T) -> fn() -> Task<T> {
    return async fn() -> T {
        await yield_now()
        return init
    }
}

async fn main() {
    var total = 2
    let plus: fn(int) -> Task<int> = async fn(n) {
        await yield_now()
        total += n
        return total
    }
    let a = factory("kept")
    let b = factory(9)
    let pending = plus(4)
    total = 7
    print(await pending)
    print(total)
    print(await a())
    print(await b())
}
"#,
        0,
        b"11\n11\nkept\n9\n",
        "",
    );
}

#[test]
fn mutable_closures_share_cells_and_escape() {
    let p = Project::new("shared-closures");
    p.compare(
        r#"fn make(seed: int) -> fn() -> int {
    var n = seed
    return fn() -> int {
        n += 1
        return n
    }
}

fn main() {
    let next = make(2)
    print(next())
    print(next())
    var label = "old"
    let read = fn() -> str { return label }
    let write_label = fn(text: str) { label = text }
    write_label("new")
    print(read())
    label = "again"
    print(read())
}
"#,
        0,
        b"3\n4\nnew\nagain\n",
        "",
    );
}

#[test]
fn nested_generic_closures_keep_distinct_shared_cells() {
    let p = Project::new("nested-generic-cells");
    p.compare(
        r#"fn cell<T>(seed: T) -> fn(T) -> fn() -> T {
    var current = seed
    return fn(next: T) -> fn() -> T {
        current = next
        return fn() -> T { return current }
    }
}
fn main() {
    let a = cell("first")
    let b = cell(1)
    let read = a("second")
    let number = b(2)
    let sibling = a("third")
    print(read())
    print(number())
    print(sibling())
}
"#,
        0,
        b"third\n2\nthird\n",
        "",
    );
}

#[test]
fn directory_tree_and_file_stems() {
    let p = Project::new("directory-tree");
    let source = r#"import std.fs.create_dir_all
import std.fs.remove_dir
import std.fs.write_text
import std.fs.remove_file
import std.path.file_stem

fn main() {
    print(unwrap_or(file_stem("folder.name/çay.tar.gz"), "none"))
    print(unwrap_or(file_stem(".profile"), "none"))
    print(unwrap_or(file_stem("folder.name/plain/"), "none"))
    print(unwrap_or(file_stem("/"), "none"))
    print(unwrap_or(file_stem(".."), "none"))
    let path = "ROOT/one//two/"
    expect(create_dir_all(path), "create")
    expect(create_dir_all(path), "repeat")
    expect(write_text(path + "leaf", "data"), "write")
    if let Err(e) = create_dir_all(path + "leaf") { print("file") }
    if let Err(e) = remove_dir(path) { print("nonempty") }
    expect(remove_file(path + "leaf"), "unlink")
    expect(remove_dir(path), "remove")
    expect(remove_dir("ROOT/one"), "parent")
}
"#
    .replace("ROOT", p.0.to_str().unwrap());
    p.compare(
        &source,
        0,
        "çay.tar\n.profile\nplain\nnone\nnone\nfile\nnonempty\n".as_bytes(),
        "",
    );
}

#[test]
fn generic_methods_specialize_receivers_and_enforce_constraints() {
    let p = Project::new("generic-methods");
    let source = r#"protocol Named { fn label(self) -> str }
struct Item { text: str }
impl Item {
    fn label(self) -> str { return self.text }
    fn pair<T>(self, other: T) -> (str, T) { return (self.text, other) }
    fn describe<T: Named>(other: T) -> str { return other.label() }
}
fn through<T>(item: Item, value: T) -> T {
    let (label, result) = item.pair(value)
    print(label)
    return result
}
fn main() {
    let a = Item(text: "tag")
    print(through(a, 7))
    print(through(a, "word"))
    print(Item.describe(a))
}
"#;
    p.compare(source, 0, b"tag\n7\ntag\nword\ntag\n", "");
    for (invalid, message) in [
        (
            source.replace("Item.describe(a)", "Item.describe(1)"),
            "Named",
        ),
        (
            source.replace("(self.text, other)", "(missing, other)"),
            "undefined name",
        ),
        (
            source.replace("fn pair<T>(self, other: T)", "fn pair<T>(self, other: int)"),
            "cannot infer",
        ),
    ] {
        fs::write(p.0.join("bad.krm"), invalid).unwrap();
        let out = p.cli(&["check", "bad.krm"]);
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains(message),
            "{out:?}"
        );
    }
}

#[test]
fn recursive_generic_calls_reuse_declared_parameter_types() {
    let p = Project::new("recursive-generic");
    p.compare(
        r#"fn repeat<T>(value: T, n: int) -> T {
    if n == 0 { return value }
    return repeat(value, n - 1)
}
struct A { n: int }
impl A {
    fn count<T>(self, value: T, n: int) -> int {
        if n == 0 { return self.n }
        return self.count(value, n - 1)
    }
}
fn main() {
    print(A(n: 42).count("value", 4))
    print(repeat("ok", 3))
}
"#,
        0,
        b"42\nok\n",
        "",
    );
}

#[test]
fn standard_collections_are_generic_and_stable() {
    let p = Project::new("stdlib-collections");
    p.compare(
        r#"import std.iter.sorted_by
import std.iter.map
import std.iter.filter
import std.iter.fold
import std.queue.queue
import std.queue.enqueue
import std.queue.dequeue
import std.deque.deque
import std.deque.push_front
import std.deque.push_back
import std.deque.pop_front
import std.deque.pop_back
import std.deque.to_list

fn main() {
    let names = ["one", "a", "two", "bb", "c"]
    let ordered = sorted_by(names, fn(x: str, y: str) -> bool { return x.len() < y.len() })
    print(ordered.join(","))
    print(names.join(","))
    let lengths = map(ordered, fn(x: str) -> int { return x.len() })
    let keep = filter(lengths, fn(n: int) -> bool { return n > 1 })
    print(fold(keep, 0, fn(x: int, y: int) -> int { return x + y }))
    let q = queue<int>()
    for i in 0..100 { enqueue(q, i) }
    for i in 0..100 {
        if unwrap_or(dequeue(q), -1) != i { print("wrong") }
    }
    print(unwrap_or(dequeue(q), -1))
    let d = deque<str>()
    for name in names { push_back(d, name) }
    print(unwrap_or(pop_front(d), "empty"))
    push_front(d, "new")
    print(unwrap_or(pop_back(d), "empty"))
    print(to_list(d).join(","))
}
"#,
        0,
        b"a,c,bb,one,two\none,a,two,bb,c\n8\n-1\none\nc\nnew,a,two,bb\n",
        "",
    );
}

#[test]
fn standard_text_builder_and_checked_slice() {
    let p = Project::new("stdlib-text");
    p.compare(
        r#"import std.text.StringBuilder
import std.text.slice
fn main() {
    let b = StringBuilder.new()
    b.append("hi")
    b.append("🌍ç")
    print(unwrap_or(slice(b.finish(), 2, 4), "bad"))
    print(unwrap_or(slice(b.finish(), -1, 1), "invalid"))
    print(unwrap_or(slice(b.finish(), 0, 5), "invalid"))
    b.clear()
    print(b.finish().len())
}
"#,
        0,
        "🌍ç\ninvalid\ninvalid\n0\n".as_bytes(),
        "",
    );
}

#[test]
fn csv_roundtrips_multiline_fields_and_rejects_malformed_quotes() {
    let p = Project::new("stdlib-csv");
    p.compare(
        r#"import std.csv.parse
import std.csv.encode
fn main() {
    let rows = expect(parse("id,text,\r\n1,\"a,b\nç\"\"!\",\n"), "csv")
    print(rows.len())
    print(rows[1].join("|"))
    let encoded = expect(encode(rows), "encode")
    print(expect(encode(expect(parse(encoded), "roundtrip")), "again") == encoded)
    print(expect(parse(""), "empty").len())
    for bad in ["a\"b","\"a","\"a\"z","a\rb"] {
        if let Err(e) = parse(bad) { print("invalid") }
    }
    let blank: List<str> = []
    if let Err(e) = encode([blank]) { print("no columns") }
}
"#,
        0,
        "2\n1|a,b\nç\"!|\ntrue\n0\ninvalid\ninvalid\ninvalid\ninvalid\nno columns\n".as_bytes(),
        "",
    );
}

#[test]
fn native_standard_hashes_regex_and_datetime() {
    let p = Project::new("standard-native");
    p.compare(r#"import std.crypto.sha256
import std.crypto.hmac_sha256
import std.crypto.secure_eq
import std.encoding.hex_encode
import std.time.parse_rfc3339
import std.time.format_rfc3339
import std.regex.is_match

fn main() {
    let digest = sha256("abc".to_bytes())
    print(hex_encode(digest))
    print(secure_eq(digest, sha256("abc".to_bytes())))
    print(secure_eq(digest, sha256("abd".to_bytes())))
    print(secure_eq(digest, "".to_bytes()))
    print(hex_encode(hmac_sha256("key".to_bytes(), "The quick brown fox jumps over the lazy dog".to_bytes())))
    print("straße".to_upper())
    print("ΟΣ".to_lower())
    print(expect(is_match("^[çö]+$", "çöö"), "regex"))
    if let Err(e) = is_match("[", "text") { print("invalid regex") }
    let epoch = expect(parse_rfc3339("1970-01-01T03:00:00+03:00"), "parse")
    print(epoch)
    print(expect(format_rfc3339(epoch, -330), "format"))
    if let Err(e) = parse_rfc3339("2025-02-29T00:00:00Z") { print("invalid date") }
    if let Err(e) = format_rfc3339(epoch, 1440) { print("invalid offset") }
}
"#,0,concat!("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad\ntrue\nfalse\nfalse\n",
"f7bc83f430538424b13298e6aa6fb143ef4d59a14946175997479dbc2d1a3cd8\n",
"STRASSE\nος\ntrue\ninvalid regex\n0\n1969-12-31T18:30:00-05:30\ninvalid date\ninvalid offset\n").as_bytes(),"");
}

#[test]
fn metadata_walk_and_private_temporary_files() {
    let p = Project::new("stdlib-fs");
    let dir = p.0.join("files");
    fs::create_dir_all(dir.join("child")).unwrap();
    fs::write(dir.join("child/text"), "abc").unwrap();
    std::os::unix::fs::symlink(&dir, dir.join("link")).unwrap();
    let source = r#"import std.walk.files
import std.fs.size
import std.fs.modified_unix
import std.fs.remove_file
import std.fs.temp_file
fn main() {
    let names = expect(files("ROOT"), "walk")
    print(names.len())
    print(expect(size(names[0]), "size"))
    print(expect(modified_unix(names[0]), "modified") > 0)
    let a = expect(temp_file("ROOT"), "temp")
    let b = expect(temp_file("ROOT"), "temp")
    print(a != b)
    expect(remove_file(a), "remove")
    expect(remove_file(b), "remove")
    if let Err(e) = size(a) { print("missing") }
    if let Err(e) = files(a) { print("missing root") }
}
"#
    .replace("ROOT", dir.to_str().unwrap());
    p.compare(&source, 0, b"1\n3\ntrue\ntrue\nmissing\nmissing root\n", "");
}

#[test]
fn duration_and_process_deadlines() {
    let p = Project::new("stdlib-process");
    p.compare(r#"import std.duration.Duration
import std.process.output_timeout
fn main() {
    let Some(a) = Duration.from_seconds(1) else { return }
    let Some(b) = Duration.from_millis(50) else { return }
    let Some(total) = a.checked_add(b) else { return }
    print(total.as_millis())
    if let None = Duration.from_seconds(9223372036854776) { print("overflow") }
    let Some(maximum) = Duration.from_millis(9223372036854775807) else { return }
    if let None = maximum.checked_add(a) { print("sum overflow") }
    let (status, out, err) = expect(output_timeout("/bin/sh", ["-c", "printf ok; printf error >&2; exit 7"], 5000), "capture")
    print(status)
    print(out)
    print(err)
    for cmd in ["/bin/sleep 3", "exec 1>&- 2>&-; /bin/sleep 3"] {
        if let Err(e) = output_timeout("/bin/sh", ["-c", cmd], b.as_millis()) { print(e.message) }
    }
    if let Err(e) = output_timeout("/bin/true", [], 0) { print("invalid") }
}
"#,0,b"1050\noverflow\nsum overflow\n7\nok\nerror\nprocess timed out\nprocess timed out\ninvalid\n","");
}

#[test]
fn application_options_configuration_and_json_logs() {
    let p = Project::new("app-stdlib");
    p.compare(
        include_str!("../../../examples/config_cli.krm"),
        0,
        b"{\"level\":\"info\",\"event\":\"greeting\",\"message\":\"Hello, Kurumi\"}\n",
        "",
    );
    p.compare(r#"import std.args.parse_args
import std.config.parse_config
import std.log.record
fn main() {
    let cli = expect(parse_args(["app","--debug","--x=ç=y","--empty=","a","--","--debug"]), "options")
    print(unwrap_or(cli.options.get("debug"), ""))
    print(unwrap_or(cli.options.get("x"), ""))
    print(unwrap_or(cli.options.get("empty"), "missing"))
    print(cli.positional.join(","))
    if let Err(a) = parse_args(["app","--x","--x=2"]) { print(a) }
    if let Err(b) = parse_args(["app","--=2"]) { print(b) }
    let cfg = expect(parse_config(" # hello\r\n aç = a=b # data\n"), "config")
    print(unwrap_or(cfg.get("aç"), "missing"))
    if let Err(c) = parse_config("a=1\na=2") { print(c) }
    if let Err(d) = parse_config("bad") { print(d) }
    print(record("warn", "x\"", "line\nbreak"))
}"#,0,"true\nç=y\n\na,--debug\nduplicate option --x\ninvalid option name\na=b # data\nduplicate key at line 2\nexpected key=value at line 1\n{\"level\":\"warn\",\"event\":\"x\\\"\",\"message\":\"line\\nbreak\"}\n".as_bytes(),"");
}

#[test]
fn type_aliases_use_existing_native_layouts() {
    let project = Project::new("type-aliases");
    project.compare(
        include_str!("../../../examples/essentials/40_type_aliases.krm"),
        0,
        b"42\n",
        "",
    );
}

#[test]
fn priority_queue_orders_interleaved_pushes_and_pops() {
    let p = Project::new("priority-queue");
    p.compare(
        include_str!("../../../examples/essentials/41_priority_queue.krm"),
        0,
        b"renew lease\nbuild search index\ncompress logs\n",
        "",
    );
    p.compare(
        r#"import std.priority_queue.priority_queue
import std.priority_queue.push
import std.priority_queue.pop
import std.priority_queue.peek
import std.priority_queue.len
fn empty(item: Option<(int, (int, str))>) -> bool {
    return match item {
        None => true,
        Some(_) => false,
    }
}
fn main() {
    let queue = priority_queue<(int, str)>()
    print(empty(peek(queue)))
    print(empty(pop(queue)))
    for i in 0..257 {
        let priority = (i * 37) % 257
        push(queue, priority, (priority, f"job-{priority}"))
    }
    print(len(queue))
    print(expect(peek(queue), "expected first").1.1)
    for i in 0..257 {
        let item = expect(pop(queue), "expected item")
        if item.0 != i || item.1.0 != i || item.1.1 != f"job-{i}" {
            print("out of order")
            return
        }
        if i == 100 {
            push(queue, 100, (100, "duplicate"))
            print(expect(pop(queue), "expected duplicate").1.1)
        }
    }
    print(len(queue))
    print(empty(pop(queue)))
}"#,
        0,
        b"true\ntrue\n257\njob-0\nduplicate\n0\ntrue\n",
        "",
    );
}
