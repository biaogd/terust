//! One ticker for the shared runtime engine. Only tick while guest code
//! is running. A slow or idle window cannot spend another window's time.
use anyhow::{Context, Result};
use std::{
    sync::{
        OnceLock,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use wasmtime::{Store, UpdateDeadline};

const LIMIT: Duration = Duration::from_secs(1);
const TICK: Duration = Duration::from_millis(10);
static ACTIVE: AtomicUsize = AtomicUsize::new(0);
static CLOCK: OnceLock<std::io::Result<thread::Thread>> = OnceLock::new();

#[must_use]
pub(super) struct Execution;

impl Drop for Execution {
    fn drop(&mut self) {
        ACTIVE.fetch_sub(1, Ordering::SeqCst);
    }
}

pub(super) fn enter<T>(store: &mut Store<T>) -> Result<Execution> {
    let clock = CLOCK.get_or_init(|| {
        let engine = store.engine().clone();
        thread::Builder::new()
            .name("terust-plugin-clock".into())
            .spawn(move || {
                loop {
                    while ACTIVE.load(Ordering::SeqCst) == 0 {
                        thread::park();
                    }
                    thread::sleep(TICK);
                    engine.increment_epoch();
                }
            })
            .map(|handle| handle.thread().clone())
    });
    let clock = clock
        .as_ref()
        .map_err(|e| anyhow::anyhow!("{e}"))
        .context("Cannot start plugin clock")?;
    if ACTIVE.fetch_add(1, Ordering::SeqCst) == 0 {
        clock.unpark();
    }
    let execution = Execution;
    // Epochs are shared and can tick at any phase. Check monotonic time
    // instead of counting ticks so scheduling delays don't accumulate.
    let start = Instant::now();
    store.set_epoch_deadline(1);
    store.epoch_deadline_callback(move |_| {
        if start.elapsed() >= LIMIT {
            return Err(wasmtime::format_err!(
                "Plugin execution timed out after 1 second"
            ));
        }
        Ok(UpdateDeadline::Continue(1))
    });
    Ok(execution)
}
