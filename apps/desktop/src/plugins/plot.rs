//! Hover and hit testing stay inside GPUI, independent of the sampling frequency.
use super::*;
use terust_plugin_sdk::ui::{ChartOptions, Plot};

fn nearest(plot: &Plot, x: f32) -> Option<u64> {
    plot.points
        .iter()
        .min_by(|a, b| (a.x - x).abs().total_cmp(&(b.x - x).abs()))
        .map(|p| p.id)
}

impl<P: Program> Renderer<P> {
    pub(super) fn plot(
        &mut self,
        el: Div,
        plot: &Plot,
        options: ChartOptions,
        action: P::Action,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = format!("{action:?}");
        let ordinal = self.action_counts.entry(name.clone()).or_default();
        *ordinal += 1;
        let id = format!("plot-{name}-{}", *ordinal);
        let hover = self
            .plot_hover
            .as_ref()
            .filter(|(key, _)| *key == id)
            .map(|p| p.1);
        let marked = hover.or(plot.selected);
        let bounds = Rc::new(Cell::new((px(0.), px(1.))));
        let layout = bounds.clone();
        let data = Rc::new(plot.clone());
        let paint = data.clone();
        let over = data.clone();
        let keyboard = data.clone();
        let select = action.clone();
        let hit = move |mouse: Pixels| {
            let (left, width) = bounds.get();
            (mouse - left) / width.max(px(1.))
        };
        let track = hit.clone();
        let key = id.clone();
        let leave = id.clone();
        let mut graph = el
            .relative()
            .overflow_hidden()
            .id(SharedString::from(id))
            .debug_selector(|| name)
            .cursor_pointer()
            .focusable()
            .tab_stop(true)
            .child(
                canvas(
                    move |b, _, _| {
                        let inset = inset(options.variant, b.size.width);
                        layout.set((b.left() + inset, b.size.width - inset * 2.));
                    },
                    move |b, _, w, _| draw(&paint, options, b, marked, w),
                )
                .size_full(),
            )
            .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, _, cx| {
                if let Some(k) = nearest(&over, track(e.position.x)) {
                    let next = Some((key.clone(), k));
                    if next != this.plot_hover {
                        this.plot_hover = next;
                        cx.notify()
                    }
                }
            }))
            .on_hover(cx.listener(move |this, inside: &bool, _, cx| {
                if !inside && this.plot_hover.as_ref().is_some_and(|t| t.0 == leave) {
                    this.plot_hover = None;
                    cx.notify()
                }
            }))
            .on_key_down(cx.listener(move |this, e: &KeyDownEvent, _, cx| {
                let Some(last) = keyboard.points.len().checked_sub(1) else {
                    return;
                };
                let index = keyboard
                    .points
                    .iter()
                    .position(|p| Some(p.id) == keyboard.selected)
                    .unwrap_or(last);
                let to = match e.keystroke.key.as_str() {
                    "left" => index.saturating_sub(1),
                    "right" => (index + 1).min(last),
                    _ => return,
                };
                cx.stop_propagation();
                this.plot_hover = None;
                this.dispatch(select.clone(), Event::Sample(keyboard.points[to].id), cx);
            }))
            .on_click(cx.listener(move |this, e: &ClickEvent, _, cx| {
                cx.stop_propagation();
                if let Some(id) = nearest(&data, hit(e.position().x)) {
                    this.dispatch(action.clone(), Event::Sample(id), cx)
                }
            }));
        if let Some(p) = plot.points.iter().find(|p| Some(p.id) == marked) {
            graph = graph.child(
                div()
                    .absolute()
                    .top(px(4.))
                    .when(p.x > 0.5, |d| d.left(px(5.)))
                    .when(p.x <= 0.5, |d| d.right(px(5.)))
                    .max_w_full()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .bg(rgba(0x0b121df5))
                    .rounded_md()
                    .px_2()
                    .py_1()
                    .text_size(px(12.))
                    .text_color(rgb(0xe0ecfc))
                    .child(p.label.clone()),
            );
        }
        graph.into_any_element()
    }
}

// The slope at a turning point is zero. Elsewhere the harmonic mean
// keeps both control points between adjacent samples, even on irregular ticks.
fn tangent(a: f32, b: f32) -> f32 {
    if a * b <= 0. {
        0.
    } else {
        2. * a * b / (a + b)
    }
}

pub(super) fn trace(
    points: &[Point<Pixels>],
    floor: Pixels,
    color: u32,
    width: f32,
    variant: ChartVariant,
    w: &mut Window,
) {
    if points.len() < 2 {
        return;
    }
    let slope = |a: Point<Pixels>, b: Point<Pixels>| (b.y - a.y) / (b.x - a.x).max(px(0.001));
    let mut line = PathBuilder::stroke(px(width));
    line.move_to(points[0]);
    if variant != ChartVariant::Area {
        for pair in points.windows(2) {
            if variant == ChartVariant::Step {
                line.line_to(point(pair[1].x, pair[0].y));
            }
            line.line_to(pair[1]);
        }
        if let Ok(path) = line.build() {
            w.paint_path(path, rgb(color));
        }
        return;
    }
    let mut area = PathBuilder::fill();
    area.move_to(point(points[0].x, floor));
    area.line_to(points[0]);
    let mut previous = slope(points[0], points[1]);
    for (i, pair) in points.windows(2).enumerate() {
        let (a, b) = (pair[0], pair[1]);
        let delta = slope(a, b);
        let next = points.get(i + 2).map_or(delta, |&c| slope(b, c));
        let dx = (b.x - a.x) / 3.;
        if dx < px(0.8) {
            line.line_to(b);
            area.line_to(b);
        } else {
            let left = point(a.x + dx, a.y + dx * tangent(previous, delta));
            let right = point(b.x - dx, b.y - dx * tangent(delta, next));
            line.cubic_bezier_to(b, left, right);
            area.cubic_bezier_to(b, left, right);
        }
        previous = delta;
    }
    area.line_to(point(points[points.len() - 1].x, floor));
    area.close();
    if let Ok(path) = area.build() {
        w.paint_path(
            path,
            linear_gradient(
                180.,
                linear_color_stop(rgba(color << 8 | 0x3b), 0.),
                linear_color_stop(rgba(color << 8 | 0x02), 1.),
            ),
        );
    }
    if let Ok(path) = line.build() {
        w.paint_path(path, rgb(color));
    }
}

#[cfg(test)]
mod tests {
    use super::{ChartVariant, Plot, group_width, inset, nearest, px, tangent};
    use terust_plugin_sdk::ui::Sample;

    #[test]
    fn bars_fit_the_shorter_interval_and_keep_room_at_edges() {
        let data = Plot {
            colors: vec![0, 1],
            points: [0., 0.25, 1.]
                .into_iter()
                .enumerate()
                .map(|(i, x)| Sample {
                    id: i as u64,
                    x,
                    values: vec![None, Some(0.5)],
                    gap: false,
                    label: String::new(),
                })
                .collect(),
            selected: None,
        };
        let border = inset(ChartVariant::Bar, px(132.));
        assert_eq!(group_width(&data, 0, px(100.), border), px(19.5));
        assert_eq!(group_width(&data, 1, px(100.), border), px(19.5));
        assert_eq!(group_width(&data, 2, px(100.), border), border * 2.);
        assert_eq!(nearest(&data, 0.3), Some(1));
    }

    #[test]
    fn tangents_flatten_extrema_and_keep_controls_in_bounds() {
        for (a, b) in [(2., -1.), (-2., 3.), (0., 5.), (1., 0.)] {
            assert_eq!(tangent(a, b), 0.);
        }
        for (a, b) in [(1., 1.), (0.1, 200.), (-7., -1.), (12., 3.)] {
            let slope = tangent(a, b);
            assert_eq!(slope.signum(), a.signum());
            assert!(slope.abs() <= 2. * a.abs().min(b.abs()));
        }
    }
}

pub(super) fn bar(w: &mut Window, x: Pixels, floor: Pixels, h: Pixels, width: Pixels, color: u32) {
    if h > px(0.) && width > px(0.) {
        let bounds = Bounds::new(point(x - width / 2., floor - h), size(width, h));
        w.paint_quad(
            gpui::fill(bounds, rgb(color)).corner_radii((width / 4.).min(px(2.)).min(h / 2.)),
        );
    }
}

fn bars(variant: ChartVariant) -> bool {
    matches!(variant, ChartVariant::Bar | ChartVariant::StackedBar)
}

fn inset(variant: ChartVariant, width: Pixels) -> Pixels {
    if bars(variant) {
        (width / 4.).min(px(16.))
    } else {
        px(6.)
    }
}

// Preserve the sample x positions even when timestamps are uneven. Each group
// fits between its two nearest midpoints and retains slots for missing values.
fn group_width(data: &Plot, i: usize, span: Pixels, padding: Pixels) -> Pixels {
    let p = &data.points[i];
    let left = i.checked_sub(1).map_or(1., |j| p.x - data.points[j].x);
    let right = data.points.get(i + 1).map_or(1., |next| next.x - p.x);
    (span * left.min(right) * 0.78).min(padding * 2.)
}

fn draw(
    data: &Plot,
    options: ChartOptions,
    b: Bounds<Pixels>,
    marked: Option<u64>,
    w: &mut Window,
) {
    if b.size.width <= px(12.) || b.size.height <= px(16.) {
        return;
    }
    let padding = inset(options.variant, b.size.width);
    let span = b.size.width - padding * 2.;
    let at = |x: f32, y: f32| {
        point(
            b.left() + padding + span * x,
            b.bottom() - px(8.) - (b.size.height - px(16.)) * y,
        )
    };
    if options.grid > 0 {
        let mut grid = PathBuilder::stroke(px(0.8));
        for i in 0..=options.grid {
            let y = i as f32 / options.grid as f32;
            grid.move_to(at(0., y));
            grid.line_to(at(1., y));
        }
        if let Ok(path) = grid.build() {
            w.paint_path(path, rgba(0x8593ae38));
        }
    }
    let focus = data.points.iter().find(|s| Some(s.id) == marked);
    if let Some(p) = focus {
        let mut cursor = PathBuilder::stroke(px(1.));
        cursor.move_to(at(p.x, 0.));
        cursor.line_to(at(p.x, 1.));
        if let Ok(path) = cursor.build() {
            w.paint_path(path, rgba(0x8191ada0));
        }
    }
    let dot = |pt: Point<Pixels>, radius: f32, color: u32| {
        let r = px(radius);
        gpui::fill(
            Bounds::new(point(pt.x - r, pt.y - r), size(r * 2., r * 2.)),
            rgba(color),
        )
        .corner_radii(r)
    };
    let latest = data.points.last().filter(|_| options.show_latest);
    if bars(options.variant) {
        for (i, p) in data.points.iter().enumerate() {
            let group = group_width(data, i, span, padding);
            let slot = group / data.colors.len() as f32;
            let origin = at(p.x, 0.);
            if focus.or(latest).is_some_and(|s| s.id == p.id) {
                let top = at(p.x, 1.);
                let bounds = Bounds::new(
                    point(top.x - group / 2., top.y),
                    size(group, origin.y - top.y),
                );
                w.paint_quad(gpui::fill(bounds, rgba(0x8593ae38)));
            }
            let mut base = 0.;
            for (j, (&c, &v)) in data.colors.iter().zip(&p.values).enumerate() {
                if let Some(y) = v {
                    if options.variant == ChartVariant::StackedBar {
                        let bottom = at(p.x, base).y;
                        base = (base + y).min(1.);
                        let h = bottom - at(p.x, base).y;
                        if h > px(0.) {
                            let corner = point(origin.x - group / 2., bottom - h);
                            w.paint_quad(gpui::fill(Bounds::new(corner, size(group, h)), rgb(c)));
                        }
                        continue;
                    }
                    let x = origin.x - group / 2. + slot * (j as f32 + 0.5);
                    bar(w, x, origin.y, origin.y - at(p.x, y).y, slot * 0.9, c);
                }
            }
        }
    } else {
        let mut segment = Vec::with_capacity(data.points.len());
        for (j, &c) in data.colors.iter().enumerate() {
            let mut flush = |points: &mut Vec<Point<Pixels>>| {
                if points.len() == 1 {
                    w.paint_quad(dot(points[0], 2.5, c << 8 | 255));
                } else {
                    trace(points, at(0., 0.).y, c, 2.2, options.variant, w);
                }
                points.clear();
            };
            for p in &data.points {
                if p.gap || p.values[j].is_none() {
                    flush(&mut segment);
                }
                if let Some(y) = p.values[j] {
                    segment.push(at(p.x, y));
                }
            }
            flush(&mut segment);
        }
    }
    if let Some(y) = options.reference {
        let mut reference = PathBuilder::stroke(px(1.25));
        let start = at(0., y);
        let end = at(1., y);
        for i in 0..(span / px(9.)).ceil().min(4096.) as usize {
            let x = start.x + px(9.) * i as f32;
            reference.move_to(point(x, start.y));
            reference.line_to(point((x + px(5.)).min(end.x), start.y));
        }
        if let Ok(path) = reference.build() {
            w.paint_path(path, rgba(0x8996ace0));
        }
    }
    if bars(options.variant) {
        return;
    }
    if let Some(p) = focus.or(latest) {
        for (&c, &v) in data.colors.iter().zip(&p.values) {
            if let Some(y) = v {
                let pt = at(p.x, y);
                w.paint_quad(dot(pt, 6., c << 8 | 0x30));
                w.paint_quad(dot(pt, 4., 0xffffffff));
                w.paint_quad(dot(pt, 3., c << 8 | 255));
            }
        }
    }
}
