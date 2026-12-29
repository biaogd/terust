//! The only tree interpreter. Knows nothing about hosts, containers or tabs.
use gpui::{prelude::*, *};
use gpui_component::{
    Sizable,
    input::{Input, InputEvent, InputState},
    resizable::{h_resizable, resizable_panel, v_resizable},
    tooltip::Tooltip,
};
use std::{cell::Cell, collections::HashMap, ops::Range, rc::Rc};
use terust_plugin_sdk::ui::{
    ChartVariant, Event, FieldMode, Kind, Native, Node, Program, Size as Viewport,
};
#[path = "indicators.rs"]
mod indicators;
#[path = "plot.rs"]
mod plot;

fn drag_titlebar(event: &MouseDownEvent, w: &mut Window, _: &mut App) {
    #[cfg(target_os = "macos")]
    {
        use objc2::MainThreadMarker;
        use objc2_app_kit::{NSApplication, NSEventType};
        if event.click_count == 2 {
            w.titlebar_double_click();
        } else if let Some(main) = MainThreadMarker::new()
            && let Some(mouse) = NSApplication::sharedApplication(main).currentEvent()
            && mouse.r#type() == NSEventType::LeftMouseDown
            && let Some(window) = mouse.window(main)
        {
            // Give AppKit the original mouse-down only for the drag surface.
            window.performWindowDragWithEvent(&mouse);
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = event;
        w.start_window_move();
    }
}

struct Field<A> {
    state: Entity<InputState>,
    action: A,
    seen: bool,
}

struct ResizeColumn {
    owner: EntityId,
    key: (String, u16),
}

pub struct Renderer<P: Program> {
    pub(super) terminals: HashMap<u64, (AnyView, FocusHandle)>,
    plot_hover: Option<(String, u64)>,
    columns: HashMap<(String, u16), (f32, bool)>,
    grab: Pixels,
    pub model: P,
    pub(super) focus: FocusHandle,
    action_counts: HashMap<String, usize>,
    fields: HashMap<String, Field<P::Action>>,
    pub(super) popup: Option<(String, Point<Pixels>)>,
}

impl<P: Program> Renderer<P> {
    pub fn new(model: P, cx: &mut Context<Self>) -> Self {
        Self {
            terminals: HashMap::new(),
            plot_hover: None,
            model,
            columns: HashMap::new(),
            grab: px(0.),
            focus: cx.focus_handle(),
            fields: HashMap::new(),
            popup: None,
            action_counts: HashMap::new(),
        }
    }
    fn dispatch(&mut self, action: P::Action, event: Event, cx: &mut Context<Self>) {
        if self.popup.take().is_some() {
            cx.notify();
        }
        self.model.update(action, event);
        if !self.model.deferred() {
            cx.notify();
        }
    }
    fn field(&mut self, field: &Kind<P::Action>, w: &mut Window, cx: &mut Context<Self>) -> Input {
        let Kind::Input {
            key,
            mode,
            value,
            hint,
            action,
        } = field
        else {
            unreachable!()
        };
        let key = format!("{mode:?}/{key}/{hint}");
        let binding = self.fields.entry(key.clone()).or_insert_with(|| {
            let input = cx.new(|cx| {
                let state = InputState::new(w, cx)
                    .placeholder(hint.clone())
                    .default_value(value.clone());
                match mode {
                    FieldMode::Line => {
                        state.validate(|text, _| text.len() <= 4096 && !text.contains(['\r', '\n']))
                    }
                    FieldMode::Digits => state.validate(|text, _| {
                        text.len() <= 32 && text.bytes().all(|b| b.is_ascii_digit())
                    }),
                    FieldMode::Multiline => state.multi_line(true).rows(4),
                }
            });
            let multiline = *mode == FieldMode::Multiline;
            cx.subscribe_in(&input, w, move |owner, input, event: &InputEvent, _, cx| {
                let value = input.read(cx).value().to_string();
                let event = match event {
                    InputEvent::Change => Event::Change(value),
                    // Multiline Return already sent Change for its newline.
                    InputEvent::PressEnter { .. } if multiline => return,
                    InputEvent::PressEnter { .. } => Event::Submit(value),
                    _ => return,
                };
                if let Some(field) = owner.fields.get(&key)
                    && field.state == *input
                {
                    owner.dispatch(field.action.clone(), event, cx);
                }
            })
            .detach();
            Field {
                state: input,
                action: action.clone(),
                seen: true,
            }
        });
        binding.seen = true;
        binding.action = action.clone();
        let state = &binding.state;
        if !(self.model.deferred() && state.read(cx).focus_handle(cx).is_focused(w))
            && state.read(cx).value().as_ref() != value.as_str()
        {
            state.update(cx, |input, cx| input.set_value(value.clone(), w, cx));
        }
        Input::new(state)
            .small()
            .appearance(false)
            .bordered(false)
            .when(*mode == FieldMode::Multiline, |input| input.h_full())
    }

    fn control(
        &mut self,
        control: &Native,
        node: &Node<P::Action>,
        el: Div,
        ink: u32,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let children = &node.children;
        match control {
            Native::Radial {
                gauge,
                values,
                colors,
                track,
            } => {
                let chart = indicators::radial(*gauge, values.clone(), colors.clone(), *track);
                let mut ring = el
                    .relative()
                    .flex()
                    .items_center()
                    .justify_center()
                    .overflow_hidden()
                    .child(div().absolute().inset_0().child(chart));
                if let Some(label) = children.first() {
                    ring = ring.child(self.element(label, ink, w, cx));
                }
                ring.into_any_element()
            }
            Native::Heatmap {
                columns,
                values,
                low,
                high,
            } => el
                .child(indicators::heatmap(*columns, values.clone(), *low, *high))
                .into_any_element(),
            Native::VerticalSplit {
                id,
                initial,
                min_top,
                min_bottom,
            } => {
                let mut group = v_resizable(SharedString::from(id.clone()));
                for (i, child) in children.iter().enumerate() {
                    let panel = if i == 0 {
                        resizable_panel()
                            .size(px(*initial))
                            .size_range(px(*min_top)..Pixels::MAX)
                    } else {
                        resizable_panel().size_range(px(*min_bottom)..Pixels::MAX)
                    };
                    group = group.child(
                        panel.child(
                            div()
                                .size_full()
                                .flex()
                                .flex_col()
                                .overflow_hidden()
                                .debug_selector(|| format!("{id}-{i}"))
                                .child(self.element(child, ink, w, cx)),
                        ),
                    );
                }
                el.overflow_hidden().child(group).into_any_element()
            }
            Native::ScrollRow { id } => {
                let mut row = el
                    .id(SharedString::from(id.clone()))
                    .flex()
                    .items_center()
                    .overflow_x_scroll();
                for child in children {
                    row = row.child(self.element(child, ink, w, cx));
                }
                row.into_any_element()
            }
            Native::VirtualList { id, row_height } => {
                let rows = children.clone();
                let height = px(*row_height);
                let list = uniform_list(
                    SharedString::from(id.clone()),
                    rows.len(),
                    cx.processor(move |this, range: Range<usize>, w, cx| {
                        range
                            .map(|i| {
                                div()
                                    .w_full()
                                    .h(height)
                                    .overflow_hidden()
                                    .child(this.element(&rows[i], ink, w, cx))
                            })
                            .collect::<Vec<_>>()
                    }),
                )
                .size_full();
                el.overflow_hidden().child(list).into_any_element()
            }
            Native::TableCell {
                table,
                column,
                width,
                header,
            } => {
                let key = (table.clone(), *column);
                let current = self
                    .columns
                    .get_mut(&key)
                    .map(|(width, seen)| {
                        *seen = true;
                        *width
                    })
                    .unwrap_or(*width);
                let mut cell = el
                    .debug_selector(|| {
                        format!(
                            "{}-{table}-{column}",
                            if *header { "heading" } else { "cell" }
                        )
                    })
                    .relative()
                    .w(px(current))
                    .h_full()
                    .flex()
                    .flex_col()
                    .justify_center();
                if let Some(content) = children.first() {
                    cell = cell.child(self.element(content, ink, w, cx));
                }
                if *header {
                    let initial = *width;
                    let name = format!("resize-{table}-{column}");
                    let handle = div()
                        .id(SharedString::from(name.clone()))
                        .debug_selector(|| name)
                        .absolute()
                        .left(px(-10.))
                        .top_0()
                        .w(px(8.))
                        .h_full()
                        .cursor(CursorStyle::ResizeColumn)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(div().h(px(16.)).w(px(1.)).bg(rgba((ink << 8) | 140)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, e: &MouseDownEvent, _, cx| {
                                this.grab = e.position.x;
                                cx.stop_propagation();
                            }),
                        )
                        .on_drag(
                            ResizeColumn {
                                owner: cx.entity_id(),
                                key: key.clone(),
                            },
                            |_, _, _, cx| cx.new(|_| Empty),
                        )
                        .on_drag_move(cx.listener(
                            move |this, e: &DragMoveEvent<ResizeColumn>, _, cx| {
                                let drag = e.drag(cx);
                                if drag.owner == cx.entity_id() && drag.key == key {
                                    let delta: f32 = (this.grab - e.event.position.x).into();
                                    let (width, _) =
                                        this.columns.entry(key.clone()).or_insert((initial, true));
                                    *width =
                                        (*width + delta).clamp(initial.min(56.), initial + 72.);
                                    this.grab = e.event.position.x;
                                    cx.notify();
                                }
                            },
                        ));
                    cell = cell.child(handle);
                }
                cell.into_any_element()
            }
            Native::Spinner => el
                .child(
                    gpui_component::spinner::Spinner::new()
                        .icon(
                            gpui_component::Icon::default()
                                .path(self.model.icon_path("refresh".into())),
                        )
                        .small()
                        .color(rgb(ink).into()),
                )
                .into_any_element(),
            Native::Progress(amount) => el
                .overflow_hidden()
                .child(
                    div()
                        .h_full()
                        .w(relative(*amount))
                        .rounded(px(node.style.radius))
                        .bg(rgb(ink)),
                )
                .into_any_element(),
            Native::Stack => {
                let mut layers = el.relative().size_full();
                for layer in children {
                    layers = layers.child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .flex_col()
                            .occlude()
                            .child(self.element(layer, ink, w, cx)),
                    );
                }
                layers.into_any_element()
            }
            Native::Split {
                id,
                initial,
                min,
                max,
            } => {
                let mut group = h_resizable(SharedString::from(id.clone()));
                for (index, child) in children.iter().enumerate() {
                    let mut panel = resizable_panel();
                    if index == 0 {
                        panel = panel.size(px(*initial)).size_range(px(*min)..px(*max));
                    }
                    group = group.child(
                        panel.child(
                            div()
                                .size_full()
                                .flex()
                                .flex_col()
                                .overflow_hidden()
                                .child(self.element(child, ink, w, cx)),
                        ),
                    );
                }
                el.overflow_hidden().child(group).into_any_element()
            }
            Native::Popup { id, context } => {
                let [trigger, content] = children.as_slice() else {
                    return el.into_any_element();
                };
                let key = id.clone();
                let edge = Rc::new(Cell::new(None));
                let measured = edge.clone();
                let mut anchor = el
                    .on_children_prepainted(move |bounds, _, _| {
                        measured.set(
                            bounds
                                .first()
                                .map(|b| b.bottom_left() + point(px(0.), px(4.))),
                        );
                    })
                    .id(SharedString::from(id.clone()))
                    .debug_selector(|| id.clone())
                    .child(self.element(trigger, ink, w, cx));
                if let Some((open, pos)) = &self.popup
                    && open == id
                {
                    let point = *pos;
                    let menu = div()
                        .occlude()
                        .shadow_lg()
                        .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                            this.popup = None;
                            cx.notify();
                        }))
                        .child(self.element(content, ink, w, cx));
                    anchor = anchor.child(
                        deferred(anchored().position(point).snap_to_window().child(menu))
                            .with_priority(2),
                    );
                }
                if *context {
                    anchor = anchor.on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, e: &MouseDownEvent, w, cx| {
                            this.popup = Some((key.clone(), e.position));
                            w.focus(&this.focus);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    );
                } else {
                    anchor =
                        anchor
                            .cursor_pointer()
                            .focusable()
                            .tab_stop(true)
                            .on_click(cx.listener(move |this, e: &ClickEvent, w, cx| {
                                this.popup =
                                    Some((key.clone(), edge.get().unwrap_or(e.position())));
                                w.focus(&this.focus);
                                cx.stop_propagation();
                                cx.notify();
                            }));
                }
                anchor.into_any_element()
            }
        }
    }

    fn element(
        &mut self,
        node: &Node<P::Action>,
        inherited: u32,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let style = &node.style;
        let ink = style.color.unwrap_or(inherited);
        let mut el = div()
            .min_w_0()
            .min_h_0()
            .flex_none()
            .when(style.flex, |el| el.flex_1())
            .when_some(style.width, |el, v| el.w(px(v)))
            .when_some(style.height, |el, v| el.h(px(v)))
            .px(px(style.padding.0))
            .py(px(style.padding.1))
            .gap(px(style.gap))
            .rounded(px(style.radius))
            .when_some(style.background, |el, c| el.bg(rgba(c)))
            .when_some(style.color, |el, c| el.text_color(rgb(c)))
            .when_some(style.size, |el, n| {
                el.text_size(px(n)).line_height(px(n * 1.38))
            })
            .when(style.bold, |el| el.font_weight(FontWeight::SEMIBOLD))
            .when(style.mono, |el| {
                el.font_family(if cfg!(target_os = "macos") {
                    "Menlo"
                } else {
                    "monospace"
                })
            })
            .when_some(style.border, |el, c| el.border_1().border_color(rgb(c)))
            .when_some(style.hover, |el, c| el.hover(move |el| el.bg(rgb(c))))
            .when_some(style.position, |el, (x, y)| {
                el.absolute().left(px(x)).top(px(y)).occlude()
            })
            .when(style.drag, |el| {
                el.on_mouse_down(MouseButton::Left, drag_titlebar)
            });
        el = match &node.kind {
            Kind::StretchRow => el.flex().flex_row(),
            Kind::Terminal { id, visible, .. } => {
                let Some((view, _)) = self.terminals.get(id).filter(|_| *visible) else {
                    return div().hidden().absolute().into_any_element();
                };
                return el
                    .overflow_hidden()
                    .occlude()
                    .debug_selector(|| format!("terminal-{id}"))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                    .child(view.clone())
                    .into_any_element();
            }
            Kind::Row if style.align_start => el.flex().flex_row().items_start(),
            Kind::Row | Kind::MenuRow => el.flex().flex_row().items_center(),
            Kind::Constraints {
                min_width,
                max_width,
                min_height,
                max_height,
            } => el
                .flex()
                .flex_col()
                .min_w(px(*min_width))
                .max_w(px(*max_width))
                .min_h(px(*min_height))
                .max_h(px(*max_height))
                .overflow_hidden(),
            Kind::Column => el.flex().flex_col(),
            Kind::Text(value) => el
                .overflow_hidden()
                .when(!style.wrap, |s| s.whitespace_nowrap())
                .child(value.clone()),
            Kind::Icon(name) => el.child(
                svg()
                    .path(self.model.icon_path(name.clone()))
                    .text_color(rgb(ink))
                    .size_full(),
            ),
            Kind::Area(samples) => el.child(chart(
                samples.clone(),
                style.color.unwrap_or(0xffffff),
                ChartVariant::Area,
            )),
            Kind::Sparkline { values, variant } => el.child(chart(values.clone(), ink, *variant)),
            Kind::Plot(data) | Kind::Chart { data, .. } => {
                let options = match &node.kind {
                    Kind::Chart { options, .. } => *options,
                    _ => Default::default(),
                };
                return self.plot(
                    el,
                    data,
                    options,
                    node.press.clone().expect("validated chart action"),
                    cx,
                );
            }
            Kind::Native(control) => {
                return self.control(control, node, el, ink, w, cx);
            }
            Kind::Input { key, .. } => el
                .debug_selector(|| key.clone())
                // Consume the propagated Enter action after the single-line field emits Submit.
                .on_action(|_: &gpui_component::input::Enter, _, cx| cx.stop_propagation())
                .child(self.field(&node.kind, w, cx)),
        };
        if style.center {
            el = el.items_center().justify_center();
        }
        for child in &node.children {
            el = el.child(self.element(child, ink, w, cx));
        }
        if let Some(action) = node.context.clone() {
            el = el.on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, w, cx| {
                    cx.stop_propagation();
                    w.focus(&this.focus);
                    this.dispatch(
                        action.clone(),
                        Event::Press(e.position.x.into(), e.position.y.into()),
                        cx,
                    );
                }),
            );
        }
        if let Some(action) = node.press.clone() {
            let keep_open = matches!(node.kind, Kind::MenuRow);
            let clipboard = node.clipboard.clone();
            let name = format!("{action:?}");
            // Two controls may send the same message (e.g. toolbar and menu).
            let occurrence = self.action_counts.entry(name.clone()).or_default();
            *occurrence += 1;
            return el
                .id((SharedString::from(name.clone()), *occurrence))
                .debug_selector(|| name)
                .focusable()
                .tab_stop(true)
                .when_some(style.tooltip.clone(), |el, tip| {
                    el.tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx))
                })
                .cursor_pointer()
                .on_click(cx.listener(move |this, e: &ClickEvent, w, cx| {
                    cx.stop_propagation();
                    w.focus(&this.focus);
                    if let Some(value) = &clipboard
                        && value.len() <= 256 * 1024
                        && this.model.allow_copy()
                    {
                        cx.write_to_clipboard(ClipboardItem::new_string(value.clone()));
                    }
                    let p = e.position();
                    let event = Event::Press(p.x.into(), p.y.into());
                    if keep_open {
                        this.model.update(action.clone(), event);
                        cx.notify();
                    } else {
                        this.dispatch(action.clone(), event, cx);
                    }
                }))
                .into_any_element();
        }
        if let Some(tip) = style.tooltip.clone() {
            return el
                .id(SharedString::from(tip.clone()))
                .tooltip(move |w, cx| Tooltip::new(tip.clone()).build(w, cx))
                .into_any_element();
        }
        if let Some(key) = style.scroll.clone() {
            return el
                .id(SharedString::from(key))
                .overflow_y_scroll()
                .into_any_element();
        }
        el.into_any_element()
    }
}

impl<P: Program> Render for Renderer<P> {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Virtual rows are constructed after render, during prepaint. Retire
        // bindings only after a full frame has passed without a visit.
        self.fields
            .retain(|_, field| std::mem::take(&mut field.seen));
        self.columns.retain(|_, (_, seen)| std::mem::take(seen));
        self.action_counts.clear();
        let size = w.viewport_size();
        let tree = self.model.view(Viewport {
            width: size.width.into(),
            height: size.height.into(),
        });
        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .text_size(px(14.))
            .line_height(px(19.))
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(|this, e: &KeyDownEvent, w, cx| {
                if this
                    .terminals
                    .values()
                    .any(|(_, focus)| focus.contains_focused(w, cx))
                {
                    return;
                }
                if e.keystroke.key == "escape" {
                    if this.popup.take().is_some() {
                        cx.notify();
                        cx.stop_propagation();
                        return;
                    }
                    this.model.escape();
                    if !this.model.deferred() {
                        cx.notify();
                    }
                    cx.stop_propagation();
                }
            }))
            .child(self.element(&tree, 0xffffff, w, cx))
    }
}

fn chart(samples: Vec<f32>, color: u32, variant: ChartVariant) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |b, _, w, _| {
            let n = samples.len();
            if n == 0 || b.size.width <= px(0.) || b.size.height <= px(0.) {
                return;
            }
            if variant == ChartVariant::Bar {
                let slot = b.size.width / n as f32;
                for (i, v) in samples.iter().enumerate() {
                    let x = b.left() + slot * (i as f32 + 0.5);
                    plot::bar(w, x, b.bottom(), b.size.height * *v, slot * 0.74, color);
                }
                return;
            }
            if n < 2 {
                return;
            }
            let points: Vec<_> = samples
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    point(
                        b.left() + b.size.width * (i as f32 / (n - 1) as f32),
                        b.bottom() - b.size.height * v.clamp(0., 1.),
                    )
                })
                .collect();
            plot::trace(&points, b.bottom(), color, 1.7, variant, w);
        },
    )
    .size_full()
}
