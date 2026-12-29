//! Non-interactive indicators use the same palette and geometry across plugins.
use gpui::{prelude::*, *};
use std::f32::consts::{FRAC_PI_2, TAU};

pub(super) fn radial(
    gauge: bool,
    values: Vec<f32>,
    colors: Vec<u32>,
    track: u32,
) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |b, _, w, _| {
            let side = b.size.width.min(b.size.height);
            if side < px(4.) {
                return;
            }
            let center = b.center();
            let thickness = (side * 0.105).min(px(18.));
            let radius = (side - thickness) / 2. - px(1.);
            let (start, length) = if gauge {
                (TAU * 0.375, TAU * 0.75)
            } else {
                (-FRAC_PI_2, TAU)
            };
            let mut arc = |offset: f32, span: f32, color| {
                if span <= 0. {
                    return;
                }
                let segments = (span * 180.).ceil() as usize;
                let at = |i: usize| {
                    let angle = start + length * (offset + span * i as f32 / segments as f32);
                    point(
                        center.x + radius * angle.cos(),
                        center.y + radius * angle.sin(),
                    )
                };
                let mut path = PathBuilder::stroke(thickness);
                path.move_to(at(0));
                for i in 1..=segments {
                    path.line_to(at(i));
                }
                if let Ok(path) = path.build() {
                    w.paint_path(path, rgb(color));
                }
            };
            arc(0., 1., track);
            let mut offset = 0.;
            for (&fraction, &color) in values.iter().zip(&colors) {
                let gap = if gauge || fraction >= 1. {
                    0.
                } else {
                    0.006_f32.min(fraction * 0.2)
                };
                arc(offset + gap / 2., fraction - gap, color);
                offset += fraction;
            }
        },
    )
    .size_full()
}

fn tint(low: u32, high: u32, value: f32) -> u32 {
    let mix = |shift: u32| {
        let a = ((low >> shift) & 255) as f32;
        let b = ((high >> shift) & 255) as f32;
        ((a + (b - a) * value).round() as u32) << shift
    };
    mix(16) | mix(8) | mix(0)
}

pub(super) fn heatmap(
    columns: u16,
    values: Vec<Option<f32>>,
    low: u32,
    high: u32,
) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |b, _, w, _| {
            if values.is_empty() || b.size.width <= px(0.) || b.size.height <= px(0.) {
                return;
            }
            let cols = columns as usize;
            let dx = b.size.width / cols as f32;
            let dy = b.size.height / values.len().div_ceil(cols) as f32;
            let gap = px(3.).min(dx.min(dy) * 0.2);
            let radius = px(3.).min(dx.min(dy) * 0.18);
            for (index, value) in values.iter().enumerate() {
                if let Some(v) = value {
                    let origin = point(
                        b.left() + dx * (index % cols) as f32 + gap / 2.,
                        b.top() + dy * (index / cols) as f32 + gap / 2.,
                    );
                    let cell = Bounds::new(origin, size(dx - gap, dy - gap));
                    w.paint_quad(gpui::fill(cell, rgb(tint(low, high, *v))).corner_radii(radius));
                }
            }
        },
    )
    .size_full()
}

#[cfg(test)]
mod tests {
    use super::tint;

    #[test]
    fn heatmap_interpolates_each_channel_in_both_directions() {
        assert_eq!(tint(0x00ff00, 0xff00ff, 0.), 0x00ff00);
        assert_eq!(tint(0x00ff00, 0xff00ff, 0.5), 0x808080);
        assert_eq!(tint(0x00ff00, 0xff00ff, 1.), 0xff00ff);
    }
}
