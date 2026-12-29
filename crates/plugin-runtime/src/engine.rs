use wasmtime::{Config, Engine, OptLevel};

pub const MEMORY: usize = 32 * 1024 * 1024;

pub fn new() -> wasmtime::Result<Engine> {
    let mut cfg = Config::new();
    #[cfg(feature = "js2")]
    cfg.wasm_gc(true)
        .wasm_function_references(true)
        .wasm_exceptions(true);
    cfg.epoch_interruption(true)
        .memory_reservation(MEMORY as u64)
        .cranelift_opt_level(OptLevel::Speed);
    Engine::new(&cfg)
}
