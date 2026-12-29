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
        let engine = engine::new().unwrap();
        let module = wasmtime::Module::from_binary(&engine, &wasm).unwrap();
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
