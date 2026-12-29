//! One isolated store per plugin window. No WASI or shared mutable memory.
mod deadline;
mod engine;
#[cfg(feature = "js2")]
mod js2;
mod modules;
#[cfg(feature = "quickjs")]
mod quickjs;
pub mod registry;
use anyhow::{Context, Result, ensure};
use engine::MEMORY;
use std::sync::Arc;
use terust_plugin_protocol::{
    ABI, Frame, MAX_MESSAGE, Message,
    patch::{Patch, Token},
    ui::{ChartVariant, FieldMode, Kind, Native, Node},
};
use wasmtime::{Instance, Memory, Store, StoreLimits, StoreLimitsBuilder, TypedFunc};

#[cfg(test)]
mod tests;

const MAX_NODES: usize = 4096;
const MAX_DEPTH: usize = 28;
type Tree = Node<Token>;

pub struct Output {
    /// Unchanged branches share storage with the preceding snapshot.
    /// None means no visual changes, even when a request is pending.
    pub tree: Option<Tree>,
    pub requests: Vec<terust_plugin_protocol::host::Request>,
    pub light: Option<bool>,
    pub bytes: usize,
    pub changed: usize,
}

struct State {
    limits: StoreLimits,
    #[cfg(feature = "quickjs")]
    output: Option<(usize, u32)>,
}

pub struct Guest {
    abi: u32,
    tree: Option<Tree>,
    store: Store<State>,
    js: Option<Memory>,
    memory: Memory,
    entry: Entry,
}

enum Entry {
    #[cfg(feature = "js2")]
    Js2(Box<js2::Bridge>),
    Postcard {
        reserve: TypedFunc<u32, u32>,
        dispatch: TypedFunc<(), u64>,
        error: Option<TypedFunc<(), u64>>,
    },
}

impl Guest {
    /// Current Wasm linear memory, including allocator slack, excluding JIT code.
    pub fn linear_memory_bytes(&self) -> usize {
        self.memory.data_size(&self.store) + self.js.map_or(0, |m| m.data_size(&self.store))
    }

    pub fn load(bytes: &[u8]) -> Result<Self> {
        ensure!(bytes.len() <= 4 * 1024 * 1024, "Plugin is too large");
        Self::instantiate(modules::load(bytes)?, None)
    }

    pub fn load_package(info: &registry::Manifest, bytes: &[u8]) -> Result<Self> {
        Self::from_package(info, bytes, false)
    }

    fn from_package(info: &registry::Manifest, bytes: &[u8], check: bool) -> Result<Self> {
        let guest = if info.javascript {
            #[cfg(not(feature = "quickjs"))]
            {
                let _ = check;
                anyhow::bail!("QuickJS support is disabled")
            }
            #[cfg(feature = "quickjs")]
            {
                ensure!(
                    (1..=1024 * 1024).contains(&bytes.len()) && !bytes.contains(&0),
                    "Invalid JS bundle size or embedded NUL"
                );
                std::str::from_utf8(bytes).context("Expected UTF-8 plugin.js")?;
                // The shared bridge transports opaque bytes. Its calling convention
                // stays at 8, while the JS manifest selects the UI wire format.
                let mut js = Self::instantiate(modules::quickjs()?, Some((bytes, check)))?;
                ensure!(js.abi == 8 && matches!(info.abi, 8 | 9), "Invalid JS ABI");
                js.abi = info.abi;
                js
            }
        } else {
            Self::load(bytes).context("Invalid Wasm plugin")?
        };
        ensure!(guest.abi == info.abi, "Module ABI differs from manifest");
        Ok(guest)
    }

    fn instantiate(module: wasmtime::Module, bundle: Option<(&[u8], bool)>) -> Result<Self> {
        let uses_js = module.imports().next().is_some();
        #[cfg(not(feature = "quickjs"))]
        ensure!(
            !uses_js,
            "Unexpected Wasm imports. QuickJS support is disabled."
        );
        let count = if uses_js { 2 } else { 1 };
        // The bundled JS module has an 8 MiB maximum, checked at build time.
        let limits = StoreLimitsBuilder::new()
            .memory_size(if uses_js {
                MEMORY - 8 * 1024 * 1024
            } else {
                MEMORY
            })
            .memories(count)
            .tables(count)
            .table_elements(8192)
            .instances(count)
            .build();
        let mut store = Store::new(
            module.engine(),
            State {
                limits,
                #[cfg(feature = "quickjs")]
                output: None,
            },
        );
        store.limiter(|s| &mut s.limits);
        let _execution = deadline::enter(&mut store)?;
        let (instance, js) = if uses_js {
            #[cfg(feature = "quickjs")]
            {
                let (instance, memory) = quickjs::instantiate(&mut store, &module)?;
                (instance, Some(memory))
            }
            #[cfg(not(feature = "quickjs"))]
            unreachable!()
        } else {
            (Instance::new(&mut store, &module, &[])?, None)
        };
        #[cfg(feature = "js2")]
        if !uses_js && module.get_export(js2::DISPATCH).is_some() {
            let memory = instance
                .get_memory(&mut store, "__js2b_memory")
                .context("Missing js2 linear memory")?;
            let bridge = js2::Bridge::new(&mut store, instance)?;
            return Ok(Self {
                abi: 6,
                tree: None,
                store,
                js: None,
                memory,
                entry: Entry::Js2(Box::new(bridge)),
            });
        }
        let version = instance.get_typed_func::<(), u32>(&mut store, "terust_abi")?;
        let abi = version.call(&mut store, ())?;
        ensure!(
            (ABI..=terust_plugin_protocol::LATEST_ABI).contains(&abi),
            "Unsupported plugin ABI"
        );
        let memory = instance
            .get_memory(&mut store, "memory")
            .context("Missing guest memory")?;
        let reserve = instance.get_typed_func::<u32, u32>(&mut store, "terust_reserve")?;
        let dispatch = instance.get_typed_func(&mut store, "terust_dispatch")?;
        let error = if let Some((bytes, check)) = bundle {
            let start = instance.get_typed_func::<u32, u32>(&mut store, "js_start")?;
            let error = instance.get_typed_func::<(), u64>(&mut store, "js_error")?;
            let ptr = reserve.call(&mut store, bytes.len() as u32)?;
            memory.write(&mut store, ptr as usize, bytes)?;
            if start.call(&mut store, check.into())? == 0 {
                return Err(bundle_error(&mut store, memory, &error));
            }
            Some(error)
        } else {
            None
        };
        Ok(Self {
            abi,
            tree: None,
            js,
            store,
            memory,
            entry: Entry::Postcard {
                reserve,
                dispatch,
                error,
            },
        })
    }

    pub fn send(&mut self, event: &Message<Token>) -> Result<Output> {
        let _execution = deadline::enter(&mut self.store)?;
        let (frame, len) = match &self.entry {
            #[cfg(feature = "js2")]
            Entry::Js2(bridge) => bridge.send(&mut self.store, self.memory, event)?,
            Entry::Postcard {
                reserve,
                dispatch,
                error,
            } => {
                let bytes = postcard::to_allocvec(event)?;
                ensure!(bytes.len() <= MAX_MESSAGE, "Input too large");
                let ptr = reserve.call(&mut self.store, bytes.len() as u32)?;
                self.memory.write(&mut self.store, ptr as usize, &bytes)?;
                let result = dispatch.call(&mut self.store, ())?;
                if result == 0
                    && let Some(error) = error
                {
                    return Err(bundle_error(&mut self.store, self.memory, error));
                }
                let len = result as u32 as usize;
                ensure!(len <= MAX_MESSAGE, "Plugin output too large");
                let start = (result >> 32) as usize;
                let out = self
                    .memory
                    .data(&self.store)
                    .get(start..start.saturating_add(len))
                    .context("Invalid plugin output range")?;
                let (frame, rest) = postcard::take_from_bytes::<Frame>(out)?;
                ensure!(rest.is_empty(), "Trailing plugin data");
                (frame, len)
            }
        };
        ensure!(frame.requests.len() <= 16, "Too many requests per frame");
        let changed = frame.patches.len();
        ensure!(
            self.abi >= 8
                || !frame.patches.iter().any(|p| matches!(
                    p.kind,
                    Kind::Terminal { .. }
                        | Kind::StretchRow
                        | Kind::Native(Native::VerticalSplit { .. } | Native::ScrollRow { .. })
                )),
            "This control requires ABI 8"
        );
        ensure!(
            self.abi >= 9
                || !frame.patches.iter().any(|p| matches!(
                    p.kind,
                    Kind::Chart { .. }
                        | Kind::Sparkline { .. }
                        | Kind::Constraints { .. }
                        | Kind::MenuRow
                        | Kind::Native(Native::Radial { .. } | Native::Heatmap { .. })
                )),
            "This control requires ABI 9"
        );
        let tree = apply(&mut self.tree, frame.patches)?;
        Ok(Output {
            tree,
            requests: frame.requests,
            light: frame.light,
            bytes: len,
            changed,
        })
    }
}

fn bundle_error(
    store: &mut Store<State>,
    memory: Memory,
    error: &TypedFunc<(), u64>,
) -> anyhow::Error {
    let p = error.call(&mut *store, ()).unwrap_or_default();
    let start = (p >> 32) as usize;
    let len = (p as u32 as usize).min(1024);
    let msg = memory
        .data(store)
        .get(start..start.saturating_add(len))
        .unwrap_or_default();
    anyhow::anyhow!("plugin.js: {}", String::from_utf8_lossy(msg))
}

// Patches are flat, so an untrusted guest cannot trigger recursive decoding.
// Only commit the new snapshot after validating the entire retained tree.
/// Validate a patch batch and update the retained tree atomically.
pub fn apply(cache: &mut Option<Tree>, patches: Vec<Patch>) -> Result<Option<Tree>> {
    ensure!(patches.len() <= MAX_NODES, "Too many UI patches");
    if patches.is_empty() {
        ensure!(cache.is_some(), "Missing initial UI");
        return Ok(None);
    }
    ensure!(
        patches.windows(2).all(|w| w[0].path < w[1].path),
        "Unordered UI patches"
    );
    // Insertions must supply the new child in the same frame. Bound the
    // total number of reordered slots before allocating any placeholders.
    let mut slots = MAX_NODES;
    for patch in patches.iter().filter(|p| !p.order.is_empty()) {
        ensure!(
            patch.path.len() < MAX_DEPTH && patch.order.len() == patch.children,
            "Invalid child order"
        );
        slots = slots
            .checked_sub(patch.order.len())
            .context("Too many reordered children")?;
        for (i, from) in patch.order.iter().enumerate() {
            if from.is_none() {
                let mut path = patch.path.clone();
                path.push(i);
                ensure!(
                    patches.binary_search_by(|p| p.path.cmp(&path)).is_ok(),
                    "Missing inserted child"
                );
            }
        }
    }
    let mut next = cache.clone();
    for patch in patches {
        let path = patch.path;
        ensure!(
            path.len() <= MAX_DEPTH && patch.children <= MAX_NODES,
            "Plugin UI too complex"
        );
        let mut node = Node {
            key: None,
            kind: patch.kind,
            style: patch.style,
            children: Vec::new(),
            press: patch.press,
            context: patch.context,
            clipboard: patch.clipboard,
        };
        if let Some((&index, parents)) = path.split_last() {
            let mut parent = next.as_mut().context("Missing root")?;
            for &i in parents {
                parent = Arc::make_mut(parent.children.get_mut(i).context("Missing parent")?);
            }
            ensure!(index <= parent.children.len(), "Invalid child index");
            if let Some(old) = parent.children.get_mut(index) {
                node.children = reconcile(old, patch.children, &patch.order)?;
                *old = Arc::new(node);
            } else {
                ensure!(patch.order.is_empty(), "Cannot reorder missing children");
                parent.children.push(Arc::new(node));
            }
        } else {
            if let Some(old) = next {
                node.children = reconcile(&old, patch.children, &patch.order)?;
            } else {
                ensure!(patch.order.is_empty(), "Cannot reorder missing root");
            }
            next = Some(node);
        }
    }
    let (mut nodes, mut bytes) = (MAX_NODES, MAX_MESSAGE);
    validate(
        next.as_ref().context("Missing UI")?,
        0,
        &mut nodes,
        &mut bytes,
        &mut std::collections::HashSet::new(),
    )?;
    *cache = next.clone();
    Ok(next)
}

fn reconcile(old: &Tree, count: usize, order: &[Option<usize>]) -> Result<Vec<Arc<Tree>>> {
    if order.is_empty() {
        return Ok(old.children.iter().take(count).cloned().collect());
    }
    // A source can be moved once. Never let a patch duplicate a subtree.
    let mut sources: Vec<_> = old.children.iter().map(Some).collect();
    order
        .iter()
        .map(|from| match from {
            Some(i) => sources
                .get_mut(*i)
                .and_then(Option::take)
                .cloned()
                .context("Invalid or duplicate child source"),
            None => Ok(Arc::new(Node::new(Kind::Column))),
        })
        .collect()
}

fn validate(
    node: &Tree,
    depth: usize,
    budget: &mut usize,
    bytes: &mut usize,
    terminals: &mut std::collections::HashSet<u64>,
) -> Result<()> {
    ensure!(depth <= MAX_DEPTH && *budget > 0, "Plugin UI too complex");
    *budget -= 1;
    // Individually small deltas must not accumulate unbounded payloads.
    let mut payload = node.press.as_ref().map_or(0, Vec::len)
        + node.context.as_ref().map_or(0, Vec::len)
        + node.clipboard.as_ref().map_or(0, String::len)
        + node.style.scroll.as_ref().map_or(0, String::len);
    let s = &node.style;
    if let Some(hint) = &s.tooltip {
        ensure!(hint.len() <= 512, "Tooltip too long");
        payload += hint.len();
    }
    let (x, y) = s.position.unwrap_or_default();
    ensure!(
        [
            s.width.unwrap_or_default(),
            s.height.unwrap_or_default(),
            s.padding.0,
            s.padding.1,
            s.gap,
            s.radius,
            x,
            y
        ]
        .iter()
        .all(|v| (0.0..=16384.).contains(v)),
        "Invalid layout"
    );
    ensure!(
        (6.0..=96.).contains(&s.size.unwrap_or(14.)),
        "Invalid font size"
    );
    let key_ok = |k: &str| {
        !k.is_empty() && k.len() <= 64 && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    };
    match &node.kind {
        Kind::Constraints {
            min_width,
            max_width,
            min_height,
            max_height,
        } => {
            for (min, max) in [(min_width, max_width), (min_height, max_height)] {
                ensure!(
                    *min >= 0. && min <= max && *max <= 16384.,
                    "Invalid size constraints"
                );
            }
        }
        Kind::MenuRow => ensure!(node.press.is_some(), "Missing menu action"),
        Kind::Terminal {
            id,
            options,
            on_close,
            ..
        } => {
            payload += options.title.len() + options.command.len() + on_close.len();
            ensure!(
                terminals.insert(*id)
                    && options.title.len() <= 96
                    && options.command.len() <= 1024
                    && node.children.is_empty()
                    && node.press.is_none()
                    && node.context.is_none()
                    && node.clipboard.is_none()
                    && !s.drag,
                "Invalid or duplicate terminal"
            );
        }
        Kind::Native(native) => match native {
            Native::VerticalSplit {
                id,
                initial,
                min_top,
                min_bottom,
            } => {
                payload += id.len();
                ensure!(
                    key_ok(id)
                        && node.children.len() == 2
                        && (1.0..=16384.).contains(min_top)
                        && (*min_top..=16384.).contains(initial)
                        && (1.0..=16384.).contains(min_bottom),
                    "Invalid vertical split"
                );
            }
            Native::ScrollRow { id } => {
                payload += id.len();
                ensure!(key_ok(id), "Invalid scroll row");
            }
            Native::VirtualList { id, row_height } => {
                payload += id.len();
                ensure!(
                    key_ok(id) && (1.0..=4096.).contains(row_height),
                    "Invalid virtual list"
                );
            }
            Native::Split {
                id,
                initial,
                min,
                max,
            } => {
                payload += id.len();
                ensure!(
                    key_ok(id)
                        && node.children.len() == 2
                        && *min >= 1.
                        && min <= initial
                        && initial <= max
                        && *max <= 16384.,
                    "Invalid split pane"
                );
            }
            Native::Popup { id, .. } => {
                payload += id.len();
                ensure!(key_ok(id) && node.children.len() == 2, "Invalid popup");
            }
            Native::TableCell {
                table,
                column,
                width,
                ..
            } => {
                payload += table.len();
                ensure!(
                    key_ok(table)
                        && *column < 256
                        && (1.0..=4096.).contains(width)
                        && node.children.len() == 1,
                    "Invalid table cell"
                );
            }
            Native::Spinner => ensure!(node.children.is_empty(), "Invalid spinner"),
            Native::Progress(amount) => ensure!(
                (0.0..=1.0).contains(amount) && node.children.is_empty(),
                "Invalid progress"
            ),
            Native::Radial {
                gauge,
                colors,
                values,
                ..
            } => {
                ensure!(
                    node.children.len() <= 1
                        && (1..=16).contains(&values.len())
                        && values.len() == colors.len()
                        && (!gauge || values.len() == 1)
                        && values.iter().all(|v| (0.0..=1.0).contains(v))
                        && values.iter().sum::<f32>() <= 1.00001,
                    "Invalid radial chart"
                );
                payload += values.len() * 8;
            }
            Native::Heatmap {
                columns, values, ..
            } => {
                ensure!(
                    node.children.is_empty()
                        && (1..=128).contains(columns)
                        && values.len() <= 4096
                        && values.iter().flatten().all(|v| (0.0..=1.0).contains(v)),
                    "Invalid heatmap"
                );
                payload += std::mem::size_of_val(values.as_slice());
            }
            Native::Stack => {}
        },
        Kind::Input {
            mode,
            key,
            value,
            hint,
            action,
        } => {
            payload += key.len() + value.len() + hint.len() + action.len();
            ensure!(
                key_ok(key)
                    && match mode {
                        FieldMode::Line => value.len() <= 4096 && !value.contains(['\r', '\n']),
                        FieldMode::Multiline => value.len() <= 65536,
                        FieldMode::Digits =>
                            value.len() <= 32 && value.bytes().all(|b| b.is_ascii_digit()),
                    }
                    && hint.len() <= 120
                    && !hint.contains(['\r', '\n']),
                "Invalid input"
            )
        }
        Kind::Icon(name) => {
            payload += name.len();
            ensure!(key_ok(name), "Invalid icon name")
        }
        Kind::Plot(plot) | Kind::Chart { data: plot, .. } => {
            if let Kind::Chart { options, .. } = &node.kind {
                ensure!(
                    matches!(options.grid, 0 | 2 | 4)
                        && options.reference.is_none_or(|v| (0.0..=1.0).contains(&v)),
                    "Invalid chart options"
                );
                if matches!(
                    options.variant,
                    ChartVariant::Bar | ChartVariant::StackedBar
                ) {
                    ensure!(
                        plot.points.windows(2).all(|p| p[0].x < p[1].x),
                        "Bar samples need distinct positions"
                    );
                }
                if options.variant == ChartVariant::StackedBar {
                    ensure!(
                        plot.points
                            .iter()
                            .all(|p| p.values.iter().flatten().sum::<f32>() <= 1.00001),
                        "Stacked bar exceeds the chart scale"
                    );
                }
            }
            ensure!(
                node.press.is_some()
                    && node.children.is_empty()
                    && (1..=4).contains(&plot.colors.len())
                    && plot.points.len() <= 1024
                    && plot
                        .points
                        .windows(2)
                        .all(|p| p[0].x <= p[1].x && p[0].id < p[1].id),
                "Invalid plot"
            );
            for p in &plot.points {
                ensure!(
                    (0.0..=1.0).contains(&p.x)
                        && p.values.len() == plot.colors.len()
                        && p.values.iter().flatten().all(|v| (0.0..=1.0).contains(v))
                        && p.label.len() <= 160
                        && !p.label.contains(['\r', '\n']),
                    "Invalid plot sample"
                );
                payload += 32 + p.label.len() + std::mem::size_of_val(p.values.as_slice());
            }
        }
        Kind::Area(v) | Kind::Sparkline { values: v, .. } => {
            if let Kind::Sparkline { variant, .. } = &node.kind {
                ensure!(
                    *variant != ChartVariant::StackedBar
                        && node.children.is_empty()
                        && v.iter().all(|x| (0.0..=1.0).contains(x)),
                    "Invalid sparkline"
                );
            }
            payload += std::mem::size_of_val(v.as_slice());
            ensure!(
                v.len() <= 1024 && v.iter().all(|x| x.is_finite()),
                "Invalid chart"
            )
        }
        Kind::Text(t) => {
            payload += t.len();
            ensure!(t.len() <= 8192, "Text too long")
        }
        _ => {}
    }
    *bytes = bytes
        .checked_sub(payload)
        .context("Plugin UI payload too large")?;
    for child in &node.children {
        validate(child, depth + 1, budget, bytes, terminals)?
    }
    Ok(())
}
