//! The only optional imports are a synchronous render and result copy.
//! The two guests share a deadline, but neither sees the other's pointers.
use super::{MAX_MESSAGE, State, modules};
use wasmtime::{Caller, Instance, Linker, Memory, Module, Store, ensure, format_err};

const NS: &str = "terust:quickjs/v1";
const LIMIT: u64 = MAX_MESSAGE as u64;

fn guest_memory(caller: &mut Caller<'_, State>) -> wasmtime::Result<Memory> {
    caller
        .get_export("memory")
        .and_then(|e| e.into_memory())
        .ok_or_else(|| format_err!("No caller memory"))
}

pub fn instantiate(
    store: &mut Store<State>,
    module: &Module,
) -> anyhow::Result<(Instance, Memory)> {
    anyhow::ensure!(
        module.imports().all(|i| i.module() == NS
            && matches!(i.name(), "render" | "read")
            && i.ty().func().is_some()),
        "Unsupported plugin import"
    );
    let js = Instance::new(&mut *store, &modules::quickjs()?, &[])?;
    let memory = js.get_memory(&mut *store, "memory").unwrap();
    let reserve = js.get_typed_func::<(u32, u32), u32>(&mut *store, "js_reserve")?;
    let run = js.get_typed_func::<(u32, u32), u64>(&mut *store, "js_render")?;
    let mut linker = Linker::<State>::new(module.engine());
    linker.func_wrap(
        NS,
        "render",
        move |mut caller: Caller<'_, State>,
              code: u32,
              len: u32,
              props: u32,
              size: u32|
              -> wasmtime::Result<u32> {
            ensure!(
                u64::from(len) + u64::from(size) <= LIMIT,
                "QuickJS input too large"
            );
            ensure!(caller.data().output.is_none(), "Unconsumed QuickJS output");
            let source = guest_memory(&mut caller)?;
            let at = reserve.call(&mut caller, (len, size))? as usize;
            for (from, n, to) in [(code, len, at), (props, size, at + len as usize + 1)] {
                let mut data = vec![0; n as usize];
                source.read(&caller, from as usize, &mut data)?;
                memory.write(&mut caller, to, &data)?;
            }
            let result = run.call(&mut caller, (len, size))?;
            let length = result as u32;
            ensure!(
                length > 0 && u64::from(length) <= LIMIT,
                "QuickJS render failed or too large"
            );
            caller.data_mut().output = Some(((result >> 32) as usize, length));
            Ok(length)
        },
    )?;
    linker.func_wrap(
        NS,
        "read",
        move |mut caller: Caller<'_, State>, target: u32, cap: u32| -> wasmtime::Result<()> {
            let (at, n) = caller
                .data_mut()
                .output
                .take()
                .ok_or_else(|| format_err!("Missing QuickJS output"))?;
            ensure!(cap == n, "Wrong QuickJS output capacity");
            let dst = guest_memory(&mut caller)?;
            let mut data = vec![0; n as usize];
            memory.read(&caller, at, &mut data)?;
            dst.write(&mut caller, target as usize, &data)?;
            Ok(())
        },
    )?;
    Ok((linker.instantiate(store, module)?, memory))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(program: &str) -> impl FnMut() -> String + use<> {
        let module = modules::quickjs().unwrap();
        let mut store = Store::new(module.engine(), ());
        let _execution = crate::deadline::enter(&mut store).unwrap();
        let js = Instance::new(&mut store, &module, &[]).unwrap();
        let memory = js.get_memory(&mut store, "memory").unwrap();
        let reserve = js
            .get_typed_func::<(u32, u32), u32>(&mut store, "js_reserve")
            .unwrap();
        let render = js
            .get_typed_func::<(u32, u32), u64>(&mut store, "js_render")
            .unwrap();
        let mut code = program.to_owned();
        move || {
            let _execution = crate::deadline::enter(&mut store).unwrap();
            let args = (code.len() as u32, 2);
            let at = reserve.call(&mut store, args).unwrap() as usize;
            memory.write(&mut store, at, code.as_bytes()).unwrap();
            memory
                .write(&mut store, at + code.len() + 1, b"{}")
                .unwrap();
            code.clear();
            let packed = render.call(&mut store, args).unwrap();
            let mut bytes = vec![0; packed as u32 as usize];
            memory
                .read(&store, (packed >> 32) as usize, &mut bytes)
                .unwrap();
            String::from_utf8(bytes).unwrap()
        }
    }

    #[test]
    fn shared_module_keeps_globals_private_and_resets_on_reopen() {
        let first_module = modules::quickjs().unwrap();
        assert!(Module::same(&first_module, &modules::quickjs().unwrap()));
        let program = "let n=0; globalThis.render=()=>++n";
        let mut first = window(program);
        assert_eq!(first(), "1");
        let mut other = window("let n=10; globalThis.render=()=>++n");
        assert_eq!(other(), "11");
        assert_eq!(first(), "2");
        drop(first);
        assert_eq!(window(program)(), "1");
        assert_eq!(other(), "12");
    }
}
