#[cfg(feature = "quickjs")]
#[path = "src/engine.rs"]
mod engine;

fn main() {
    println!("cargo:rerun-if-changed=src/engine.rs");
    #[cfg(feature = "quickjs")]
    {
        use std::{env, fs, path::PathBuf};
        let source = "../../target/quickjs/quickjs.wasm";
        println!("cargo:rerun-if-changed={source}");
        let wasm = fs::read(source)
            .expect("Run sh runtimes/quickjs/build.sh before building with quickjs");
        // Cranelift can exhaust the Windows build script's main stack on QuickJS.
        // Reserve the extra stack only for this build-time compilation.
        let module = std::thread::Builder::new()
            .name("quickjs-aot".into())
            .stack_size(16 * 1024 * 1024)
            .spawn(move || wasmtime::Module::from_binary(&engine::new()?, &wasm))
            .expect("spawn QuickJS compiler")
            .join()
            .expect("QuickJS compiler panicked")
            .expect("compile QuickJS");
        assert!(
            module.imports().next().is_none(),
            "QuickJS must be self-contained"
        );
        let memory = module.get_export("memory").unwrap();
        let memory = memory.memory().unwrap();
        assert!(memory.maximum().is_some_and(|pages| pages <= 128) && memory.page_size() == 65536);
        assert!(
            env::var("HOST").unwrap() == env::var("TARGET").unwrap(),
            "Build QuickJS AOT on the target platform"
        );
        let path = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("quickjs.cwasm");
        fs::write(path, module.serialize().unwrap()).unwrap();
    }
}
