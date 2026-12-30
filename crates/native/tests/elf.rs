#![cfg(all(target_os = "linux", target_arch = "x86_64", target_env = "gnu"))]

use kurumi_compiler::{check, mir};
use std::{fs, path::Path, process::Command};

fn tool(dir: &Path, cmd: &str, args: &[&str]) -> String {
    let output = Command::new(cmd)
        .args(args)
        .env("LC_ALL", "C")
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(output.status.success(), "{cmd}: {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn object_relocations_pie_and_sysv_stack_alignment() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("elf-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let src = br#"fn main(){f(1,2,3,4,5,6,7)}
        fn f(a:int,b:int,c:int,d:int,e:int,f0:int,g:int){
            if (a+b+c+d+e+f0)*2==42 && g==7 {print("ok")}
        }"#;
    let program = mir::lower(&check("abi.krm", src)).unwrap();
    fs::write(root.join("support.c"), kurumi_native::SUPPORT).unwrap();
    fs::write(root.join("libkurumi.a"), kurumi_native::RUNTIME).unwrap();
    // Observe the stack before any C prologue. A System V call pushes an
    // eight-byte return address onto a 16-byte aligned stack.
    fs::write(
        root.join("align.S"),
        r#"
.text
.globl __wrap_kr_print_v1
__wrap_kr_print_v1:
    mov %rsp, %rax
    and $15, %eax
    cmp $8, %eax
    jne bad
    jmp __real_kr_print_v1
bad:
    mov $71, %eax
    ret
.section .note.GNU-stack,"",@progbits
"#,
    )
    .unwrap();
    for release in [false, true] {
        let object = kurumi_native::object(&program, release).unwrap();
        assert_eq!(object, kurumi_native::object(&program, release).unwrap());
        fs::write(root.join("test.o"), object).unwrap();
        let headers = tool(&root, "readelf", &["-hrW", "test.o"]);
        for marker in [
            "REL (Relocatable file)",
            "X86-64",
            "R_X86_64_PLT32",
            "R_X86_64_GOTPCREL",
            "kr_print_v1",
        ] {
            assert!(headers.contains(marker), "{marker}: {headers}");
        }
        let asm = tool(&root, "objdump", &["-dr", "test.o"]);
        assert!(asm.contains("call") && asm.contains("<kr_main_v1>"));
        tool(
            &root,
            "/usr/bin/cc",
            &[
                "-fPIE",
                "-pie",
                "-Wl,--gc-sections,-u,kr_alloc_v1,-z,text,-z,noexecstack,--wrap=kr_print_v1",
                "test.o",
                "support.c",
                "align.S",
                "libkurumi.a",
                "-static-libgcc",
                "-lm",
                "-o",
                "app",
            ],
        );
        let elf = tool(&root, "readelf", &["-hldW", "app"]);
        assert!(elf.contains("DYN (Position-Independent Executable file)"));
        assert!(elf.contains("FLAGS_1") && elf.contains("PIE") && !elf.contains("TEXTREL"));
        assert!(
            elf.lines()
                .any(|l| l.contains("GNU_STACK") && l.contains(" RW "))
        );
        assert!(elf.contains("libc.so.6") && elf.contains("ld-linux-x86-64.so.2"));
        let symbols = tool(&root, "nm", &["--defined-only", "app"]);
        for name in ["kr_runtime_v1", "kr_enter_v1", "kr_leave_v1", "kr_alloc_v1"] {
            assert!(symbols.lines().any(|line| line.ends_with(name)), "{name}");
        }
        let out = Command::new(root.join("app")).env_clear().output().unwrap();
        assert!(out.status.success(), "{out:?}");
        assert_eq!(out.stdout, b"ok\n");
        assert!(out.stderr.is_empty());
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn unsigned_string_length_overflow_precedes_allocation() {
    let root =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("length-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let src = r#"fn main(){print("a" + "b")}"#;
    let program = mir::lower(&check("length.krm", src.as_bytes())).unwrap();
    fs::write(root.join("support.c"), kurumi_native::SUPPORT).unwrap();
    // Synthetic lengths are impossible on the real heap. Keep these headers
    // entirely outside the runtime and reject any third allocation.
    fs::write(
        root.join("length.c"),
        r#"
#include "support.c"
static struct { uint64_t descriptor, length; unsigned char data[1]; }
    inputs[] = {{0, UINT64_MAX, {0}}, {0, 1, {0}}};
static unsigned calls, depth;
int32_t kr_detach_v1(struct Context *ctx) { abort(); }
int32_t kr_runtime_v1(uint64_t limit, int32_t (*entry)(struct Context *, void *)) {
    int32_t status = entry(NULL, NULL);
    return calls == 2 && depth == 0 ? status : 71;
}
int32_t kr_enter_v1(struct Context *ctx, struct Frame *frame, uint64_t count) {
    memset(frame, 0, sizeof *frame + count * sizeof(void *));
    ++depth;
    return 0;
}
int32_t kr_leave_v1(struct Context *ctx, struct Frame *frame) {
    --depth;
    return 0;
}
int32_t kr_alloc_v1(struct Context *ctx, struct Frame *frame, uint64_t i,
                    uint64_t bytes, uint64_t align) {
    if (++calls > 2 || bytes != 1) return 71;
    void *p = &inputs[calls - 1];
    memcpy((unsigned char *)frame + sizeof *frame + i * sizeof p, &p, sizeof p);
    return 0;
}
int32_t kr_alloc_refs_v1(struct Context *ctx, struct Frame *frame, uint64_t i,
                         uint64_t count) {
    (void)ctx; (void)frame; (void)i; (void)count;
    return 71;
}
"#,
    )
    .unwrap();
    for release in [false, true] {
        fs::write(
            root.join("test.o"),
            kurumi_native::object(&program, release).unwrap(),
        )
        .unwrap();
        tool(
            &root,
            "/usr/bin/cc",
            &["-O2", "-pie", "test.o", "length.c", "-lm", "-o", "app"],
        );
        let out = Command::new(root.join("app")).env_clear().output().unwrap();
        assert_eq!(out.status.code(), Some(70), "{out:?}");
        assert!(out.stdout.is_empty());
        assert_eq!(
            out.stderr,
            format!(
                "runtime error at byte {}: heap exhausted\n",
                src.find('+').unwrap()
            )
            .as_bytes()
        );
    }
    fs::remove_dir_all(root).unwrap();
}
