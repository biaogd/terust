//! js2 0.73 linear target. Its public value bridge uses numeric handles and
//! UTF-16 buffers. No JS host, loader script or guest-provided native code.
use super::{Frame, MAX_MESSAGE, Message, State, Token};
use anyhow::{Context, Result, ensure};
use terust_plugin_protocol::host::Reply;
use wasmtime::{Instance, Memory, Store, TypedFunc};

pub(super) const DISPATCH: &str = "__js2b_call_any_terust_v6";

pub(super) struct Bridge {
    begin: TypedFunc<(), ()>,
    create: TypedFunc<f64, f64>,
    end: TypedFunc<(), f64>,
    call: TypedFunc<(f64, f64), f64>,
    open: TypedFunc<f64, f64>,
    address: TypedFunc<(), f64>,
    threw: TypedFunc<(), f64>,
    release: TypedFunc<f64, ()>,
}

fn checked(value: f64) -> Result<usize> {
    ensure!(
        value == f64::from(value as u32),
        "Invalid js2 offset or length"
    );
    Ok(value as usize)
}

#[cfg(test)]
#[test]
fn only_integer_wasm32_offsets_are_valid() {
    assert_eq!(checked(0.).unwrap(), 0);
    assert_eq!(checked(f64::from(u32::MAX)).unwrap(), u32::MAX as usize);
    for value in [-1., 0.5, f64::NAN, f64::INFINITY, 4294967296.] {
        assert!(checked(value).is_err());
    }
}

impl Bridge {
    pub(super) fn new(store: &mut Store<State>, instance: Instance) -> Result<Self> {
        Ok(Self {
            begin: instance.get_typed_func(&mut *store, "__js2b_begin")?,
            create: instance.get_typed_func(&mut *store, "__js2b_text_create")?,
            end: instance.get_typed_func(&mut *store, "__js2b_text_end")?,
            call: instance.get_typed_func(&mut *store, DISPATCH)?,
            open: instance.get_typed_func(&mut *store, "__js2b_text_open")?,
            address: instance.get_typed_func(&mut *store, "__js2b_text_address")?,
            threw: instance.get_typed_func(&mut *store, "__js2b_take_threw")?,
            release: instance.get_typed_func(&mut *store, "__js2b_release")?,
        })
    }
    pub(super) fn send(
        &self,
        store: &mut Store<State>,
        memory: Memory,
        event: &Message<Token>,
    ) -> Result<(Frame, usize)> {
        // Text mode for buffered commands. The Postcard SDK retains byte streams.
        let input = match event {
            Message::Reply(
                id,
                Ok(Reply::Exit {
                    code,
                    stdout,
                    stderr,
                }),
            ) => serde_json::to_string(
                &serde_json::json!({"Exit":[id,code,String::from_utf8_lossy(stdout), String::from_utf8_lossy(stderr)]}),
            )?,
            _ => serde_json::to_string(event)?,
        };
        ensure!(input.len() <= MAX_MESSAGE, "Input too large");
        self.begin.call(&mut *store, ())?;
        let result = self.exchange(store, memory, &input);
        self.release.call(&mut *store, 0.)?;
        result
    }
    fn exchange(
        &self,
        store: &mut Store<State>,
        memory: Memory,
        input: &str,
    ) -> Result<(Frame, usize)> {
        let units: Vec<u16> = input.encode_utf16().collect();
        let offset = checked(self.create.call(&mut *store, units.len() as f64)?)?;
        let dst = memory
            .data_mut(&mut *store)
            .get_mut(offset..)
            .and_then(|b| b.get_mut(..units.len() * 2))
            .context("Invalid js2 input buffer")?;
        for (pair, unit) in dst.as_chunks_mut::<2>().0.iter_mut().zip(units) {
            *pair = unit.to_le_bytes();
        }
        let arg = self.end.call(&mut *store, ())?;
        let handle = self.call.call(&mut *store, (1., arg))?;
        let threw = self.threw.call(&mut *store, ())?;
        let len = checked(self.open.call(&mut *store, handle)?)?;
        ensure!(len <= MAX_MESSAGE / 2, "Plugin output too large");
        let offset = checked(self.address.call(&mut *store, ())?)?;
        let raw = memory
            .data(&*store)
            .get(offset..)
            .and_then(|b| b.get(..len * 2))
            .context("Invalid js2 output buffer")?;
        let units = raw
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| u16::from_le_bytes(*p))
            .collect::<Vec<_>>();
        let output = String::from_utf16(&units)?;
        ensure!(
            threw == 0.,
            "js2 exception: {}",
            output.chars().take(180).collect::<String>()
        );
        Ok((serde_json::from_str(&output)?, len * 2))
    }
}
