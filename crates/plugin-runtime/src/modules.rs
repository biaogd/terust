//! Cache immutable compiled code, never stores or instances. Byte identity
//! matters: installing another build must not reuse code by id or version.
use anyhow::{Result, anyhow};
use std::{
    collections::VecDeque,
    sync::{Arc, LazyLock, Mutex, OnceLock},
};
use wasmtime::{Engine, Module};

type Compiled = std::result::Result<Module, String>;
type Entry = (Arc<[u8]>, Arc<OnceLock<Compiled>>);
static ENGINE: LazyLock<std::result::Result<Engine, String>> =
    LazyLock::new(|| super::engine::new().map_err(|e| e.to_string()));
static RECENT: Mutex<VecDeque<Entry>> = Mutex::new(VecDeque::new());

pub fn load(bytes: &[u8]) -> Result<Module> {
    let engine = ENGINE.as_ref().map_err(|e| anyhow!(e.clone()))?;
    let cell = {
        let mut cache = RECENT.lock().unwrap();
        let entry = cache
            .iter()
            .position(|(key, _)| key.as_ref() == bytes)
            .and_then(|index| cache.remove(index))
            .unwrap_or_else(|| (Arc::from(bytes), Arc::default()));
        let cell = entry.1.clone();
        cache.push_front(entry);
        cache.truncate(4);
        cell
    };
    // Other modules compile independently. Parallel opens of one plugin
    // wait only for that plugin's compilation.
    cell.get_or_init(|| Module::from_binary(engine, bytes).map_err(|e| format!("{e:#}")))
        .clone()
        .map_err(|e| anyhow!(e))
}

#[cfg(feature = "quickjs")]
pub fn quickjs() -> Result<Module> {
    static JS: OnceLock<Compiled> = OnceLock::new();
    let engine = ENGINE.as_ref().map_err(|e| anyhow!(e.clone()))?;
    JS.get_or_init(|| {
        // SAFETY: these immutable bytes were serialized by this package's
        // build script with the same engine configuration. Never accept
        // native artifacts from plugins, the registry or a runtime path.
        let aot = include_bytes!(concat!(env!("OUT_DIR"), "/quickjs.cwasm"));
        unsafe { Module::deserialize(engine, aot) }.map_err(|e| format!("{e:#}"))
    })
    .clone()
    .map_err(|e| anyhow!(e))
}
