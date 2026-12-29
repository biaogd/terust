use std::{fmt::Debug, sync::Arc};
pub use terust_plugin_protocol::ui::*;

pub trait Program: 'static {
    type Action: Clone + Debug + 'static;
    fn view(&self, size: Size) -> Node<Self::Action>;
    fn update(&mut self, action: Self::Action, event: Event);
    fn escape(&mut self);
    fn icon_path(&self, name: String) -> String {
        name
    }
    fn allow_copy(&self) -> bool {
        true
    }
    fn deferred(&self) -> bool {
        false
    }
}

pub fn terminal<M>(
    id: u64,
    options: crate::host::TerminalOptions,
    visible: bool,
    on_close: M,
) -> Node<M> {
    Node::new(Kind::Terminal {
        id,
        options,
        visible,
        on_close,
    })
}

/// Row whose children fill the available height unless explicitly sized.
pub fn stretch_row<M>(children: impl IntoIterator<Item = Node<M>>) -> Node<M> {
    Node::new(Kind::StretchRow).children(children)
}

pub fn plot<M>(data: Plot, select: M) -> Node<M> {
    Node::new(Kind::Plot(data)).click(select)
}

pub fn chart<M>(data: Plot, options: ChartOptions, select: M) -> Node<M> {
    Node::new(Kind::Chart { data, options }).click(select)
}

pub fn sparkline<M>(values: Vec<f32>, variant: ChartVariant, color: u32) -> Node<M> {
    Node::new(Kind::Sparkline { values, variant }).color(color)
}

/// Normalized segments. Any unfilled part is painted in the track color.
pub fn donut<M>(values: Vec<f32>, colors: Vec<u32>, track: u32) -> Node<M> {
    Node::new(Kind::Native(Native::Radial {
        gauge: false,
        values,
        colors,
        track,
    }))
    .height(132.)
}

pub fn gauge<M>(fraction: f32, color: u32, track: u32) -> Node<M> {
    Node::new(Kind::Native(Native::Radial {
        gauge: true,
        values: vec![fraction],
        colors: vec![color],
        track,
    }))
    .height(132.)
}

pub fn heatmap<M>(columns: u16, values: Vec<Option<f32>>, low: u32, high: u32) -> Node<M> {
    Node::new(Kind::Native(Native::Heatmap {
        columns,
        values,
        low,
        high,
    }))
    .height(112.)
}

pub fn constraints<M>(width: (f32, f32), height: (f32, f32), child: Node<M>) -> Node<M> {
    Node::new(Kind::Constraints {
        min_width: width.0,
        max_width: width.1,
        min_height: height.0,
        max_height: height.1,
    })
    .child(child)
}

pub fn menu_row<M>(children: impl IntoIterator<Item = Node<M>>, action: M) -> Node<M> {
    Node::new(Kind::MenuRow).children(children).click(action)
}

/// One cached component. Include every render dependency in the props.
/// Reusing the Arc also lets diff skip the entire subtree.
pub struct Memo<P, V>(Option<(P, Arc<V>)>);

impl<P, V> Default for Memo<P, V> {
    fn default() -> Self {
        Self(None)
    }
}

impl<P: PartialEq, V> Memo<P, V> {
    pub fn render(&mut self, props: P, build: impl FnOnce() -> V) -> Arc<V> {
        if let Some((prev, node)) = &self.0
            && prev == &props
        {
            return node.clone();
        }
        let node = Arc::new(build());
        self.0 = Some((props, node.clone()));
        node
    }
}

pub fn row<M>(children: impl IntoIterator<Item = Node<M>>) -> Node<M> {
    Node::new(Kind::Row).children(children)
}
pub fn col<M>(children: impl IntoIterator<Item = Node<M>>) -> Node<M> {
    Node::new(Kind::Column).children(children)
}
pub fn text<M>(s: impl Into<String>) -> Node<M> {
    Node::new(Kind::Text(s.into()))
}
pub fn icon<M>(name: &'static str, side: f32) -> Node<M> {
    Node::new(Kind::Icon(name.into())).width(side).height(side)
}
pub fn area<M>(samples: Vec<f32>, color: u32) -> Node<M> {
    Node::new(Kind::Area(samples)).color(color)
}
pub fn input<M>(key: &'static str, value: &str, hint: &'static str, action: M) -> Node<M> {
    Node::new(Kind::Input {
        mode: FieldMode::Line,
        key: key.into(),
        value: value.to_owned(),
        hint: hint.into(),
        action,
    })
}
pub fn spacer<M>() -> Node<M> {
    col([]).flex()
}

/// All rows use the same column widths. A flexible column receives the remainder.
pub fn cells<M, const N: usize>(widths: [Option<f32>; N], cells: [Node<M>; N]) -> Node<M> {
    row(cells
        .into_iter()
        .zip(widths)
        .map(|(cell, width)| match width {
            Some(w) => cell.width(w),
            None => cell.flex(),
        }))
}
