use std::{env, path::PathBuf, process::Command};

fn main() {
    if env::var("TARGET").unwrap() != "wasm32-unknown-unknown" {
        return;
    }
    let src = PathBuf::from(env::var_os("QJS_SRC").expect("Run sh runtimes/quickjs/build.sh"));
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    println!("cargo:rerun-if-env-changed=QJS_SRC");
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=bridge.c");
    // Ask Zig for the exact WASI libc matching its headers. Only the math and
    // string routines we use survive linking. No WASI host is provided.
    let probe = Command::new("zig")
        .args([
            "cc",
            "-target",
            "wasm32-wasi",
            "-O2",
            "-nostartfiles",
            "-Wl,--no-entry",
            "-x",
            "c",
            "/dev/null",
            "-v",
            "-o",
        ])
        .arg(out.join("probe.wasm"))
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&probe.stderr);
    assert!(probe.status.success(), "{log}");
    let link = log
        .lines()
        .rev()
        .find(|s| s.contains("wasm-ld"))
        .expect("Zig wasm-ld command");
    for name in [
        "bridge",
        "quickjs",
        "cutils",
        "libregexp",
        "libunicode",
        "dtoa",
    ] {
        let file = if name == "bridge" {
            PathBuf::from("bridge.c")
        } else {
            src.join(format!("{name}.c"))
        };
        let object = out.join(format!("{name}.o"));
        // QuickJS's portable single-threaded path. dtoa includes setjmp.h
        // but never calls it. WASI libc would otherwise require Wasm EH.
        assert!(
            Command::new("zig")
                .args([
                    "cc",
                    "-target",
                    "wasm32-wasi",
                    "-Oz",
                    "-g0",
                    "-fno-sanitize=all",
                    "-D_GNU_SOURCE",
                    "-DEMSCRIPTEN",
                    "-DNDEBUG",
                    "-D_SETJMP_H",
                    "-DCONFIG_VERSION=\"2025-09-13\"",
                    "-I"
                ])
                .arg(&src)
                .arg("-c")
                .arg(file)
                .arg("-o")
                .arg(&object)
                .status()
                .unwrap()
                .success()
        );
        println!("cargo:rustc-link-arg={}", object.display());
    }
    for name in ["/libc.a", "/libzigc.a", "/libcompiler_rt.a"] {
        let lib = link
            .split_whitespace()
            .find(|s| s.ends_with(name))
            .expect("Zig support archive");
        println!("cargo:rustc-link-arg={lib}");
    }
    println!("cargo:rustc-link-arg=--max-memory=8388608");
}
