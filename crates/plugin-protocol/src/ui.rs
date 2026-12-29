//! A renderer-independent tree. User actions are values, never GPUI closures.
use serde::{Deserialize, Serialize};
use std::{fmt::Debug, sync::Arc};

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct Size {
    pub width: f32,
    pub height: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Event {
    Press(f32, f32),
    Change(String),
    Submit(String),
    Sample(u64),
    /// A terminal exited normally, was closed, or could not be opened.
    TerminalClosed(Result<(), String>),
}

/// A filled 36x36 monochrome SVG path. Only path data can be supplied, never XML.
pub fn valid_icon_path(data: &str) -> bool {
    (1..=1024).contains(&data.len())
        && data.starts_with(['M', 'm'])
        && data
            .bytes()
            .all(|c| c.is_ascii_digit() || b"MmZzLlHhVvCcSsQqTtAa.,+- ".contains(&c))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FieldMode {
    Line,
    Multiline,
    Digits,
}

/// Layout and interaction owned by the desktop renderer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Native {
    VirtualList {
        id: String,
        row_height: f32,
    },
    Split {
        id: String,
        initial: f32,
        min: f32,
        max: f32,
    },
    Popup {
        id: String,
        context: bool,
    },
    TableCell {
        table: String,
        column: u16,
        width: f32,
        header: bool,
    },
    Spinner,
    Progress(f32),
    Stack,
    VerticalSplit {
        id: String,
        initial: f32,
        min_top: f32,
        min_bottom: f32,
    },
    ScrollRow {
        id: String,
    },
    /// ABI 9. One optional centered label, with all geometry painted by the host.
    Radial {
        gauge: bool,
        values: Vec<f32>,
        colors: Vec<u32>,
        track: u32,
    },
    Heatmap {
        columns: u16,
        values: Vec<Option<f32>>,
        low: u32,
        high: u32,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Kind<M> {
    Row,
    Column,
    Text(String),
    Icon(String),
    Area(Vec<f32>),
    Native(Native),
    Input {
        mode: FieldMode,
        key: String,
        value: String,
        hint: String,
        action: M,
    },
    Plot(Plot),
    /// ABI 8. First visible mount requires a press. Keep id and options
    /// stable. Hiding preserves the PTY, removing the node closes it.
    Terminal {
        id: u64,
        options: crate::host::TerminalOptions,
        visible: bool,
        on_close: M,
    },
    StretchRow,
    /// ABI 9. Append variants so older Area and Plot payloads keep their layout.
    Chart {
        data: Plot,
        options: ChartOptions,
    },
    Sparkline {
        values: Vec<f32>,
        variant: ChartVariant,
    },
    /// A row action that leaves its containing popup open.
    MenuRow,
    Constraints {
        min_width: f32,
        max_width: f32,
        min_height: f32,
        max_height: f32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChartVariant {
    Area,
    Line,
    Step,
    Bar,
    StackedBar,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChartOptions {
    pub variant: ChartVariant,
    /// Horizontal intervals, either 0 (hidden), 2 or 4.
    pub grid: u8,
    /// Normalized reference value on the same scale as the samples.
    pub reference: Option<f32>,
    pub show_latest: bool,
}

impl Default for ChartOptions {
    fn default() -> Self {
        Self {
            variant: ChartVariant::Area,
            grid: 4,
            reference: None,
            show_latest: true,
        }
    }
}

/// ABI 6. Normalized coordinates, increasing sample IDs and preformatted hover labels.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Plot {
    pub colors: Vec<u32>,
    pub points: Vec<Sample>,
    pub selected: Option<u64>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sample {
    pub id: u64,
    pub x: f32,
    pub values: Vec<Option<f32>>,
    pub gap: bool,
    pub label: String,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Style {
    pub width: Option<f32>,
    pub height: Option<f32>,
    pub flex: bool,
    pub center: bool,
    pub align_start: bool,
    pub padding: (f32, f32),
    pub gap: f32,
    pub radius: f32,
    pub background: Option<u32>,
    pub color: Option<u32>,
    pub hover: Option<u32>,
    pub size: Option<f32>,
    pub wrap: bool,
    pub bold: bool,
    pub mono: bool,
    pub border: Option<u32>,
    pub scroll: Option<String>,
    pub position: Option<(f32, f32)>,
    pub drag: bool,
    pub tooltip: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node<M> {
    /// Sibling identity for reconciliation. Keys stay inside the plugin.
    pub key: Option<String>,
    pub kind: Kind<M>,
    pub style: Style,
    pub children: Vec<Arc<Node<M>>>,
    pub press: Option<M>,
    pub context: Option<M>,
    pub clipboard: Option<String>,
}

impl<M> Node<M> {
    pub fn new(kind: Kind<M>) -> Self {
        Self {
            key: None,
            kind,
            style: Style::default(),
            children: Vec::new(),
            press: None,
            context: None,
            clipboard: None,
        }
    }
    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }
    pub fn shared_child(mut self, node: Arc<Self>) -> Self {
        self.children.push(node);
        self
    }
    pub fn child(mut self, node: Self) -> Self {
        self.children.push(Arc::new(node));
        self
    }
    pub fn children(mut self, nodes: impl IntoIterator<Item = Self>) -> Self {
        self.children.extend(nodes.into_iter().map(Arc::new));
        self
    }
    pub fn width(mut self, w: f32) -> Self {
        self.style.width = Some(w);
        self
    }
    pub fn height(mut self, h: f32) -> Self {
        self.style.height = Some(h);
        self
    }
    pub fn flex(mut self) -> Self {
        self.style.flex = true;
        self
    }
    pub fn align_start(mut self) -> Self {
        self.style.align_start = true;
        self
    }
    pub fn center(mut self) -> Self {
        self.style.center = true;
        self
    }
    pub fn pad(mut self, x: f32, y: f32) -> Self {
        self.style.padding = (x, y);
        self
    }
    pub fn gap(mut self, n: f32) -> Self {
        self.style.gap = n;
        self
    }
    pub fn radius(mut self, r: f32) -> Self {
        self.style.radius = r;
        self
    }
    pub fn bg(self, c: u32) -> Self {
        self.bg_alpha(c, 255)
    }
    pub fn bg_alpha(mut self, c: u32, alpha: u8) -> Self {
        self.style.background = Some(c << 8 | u32::from(alpha));
        self
    }
    pub fn color(mut self, c: u32) -> Self {
        self.style.color = Some(c);
        self
    }
    pub fn hover(mut self, c: u32) -> Self {
        self.style.hover = Some(c);
        self
    }
    pub fn font(mut self, n: f32) -> Self {
        self.style.size = Some(n);
        self
    }
    pub fn wrap(mut self) -> Self {
        self.style.wrap = true;
        self
    }
    pub fn bold(mut self) -> Self {
        self.style.bold = true;
        self
    }
    pub fn mono(mut self) -> Self {
        self.style.mono = true;
        self
    }
    pub fn border(mut self, c: u32) -> Self {
        self.style.border = Some(c);
        self
    }
    pub fn scroll(mut self, id: &'static str) -> Self {
        self.style.scroll = Some(id.to_owned());
        self.flex()
    }
    pub fn at(mut self, x: f32, y: f32) -> Self {
        self.style.position = Some((x, y));
        self
    }
    pub fn tooltip(mut self, hint: impl Into<String>) -> Self {
        self.style.tooltip = Some(hint.into());
        self
    }
    pub fn draggable(mut self) -> Self {
        self.style.drag = true;
        self
    }
    pub fn click(mut self, m: M) -> Self {
        self.press = Some(m);
        self
    }
    pub fn copy_on_click(mut self, value: &str, m: M) -> Self {
        self.clipboard = Some(value.to_owned());
        self.click(m)
    }
    pub fn right_click(mut self, m: M) -> Self {
        self.context = Some(m);
        self
    }
}
