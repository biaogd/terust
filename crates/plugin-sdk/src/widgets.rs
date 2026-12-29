//! Higher-level controls built solely from the public declaration primitives.
use crate::ui::*;

pub const BG: u32 = 0x101b27;
pub const PANEL: u32 = 0x151f2d;
pub const FILL: u32 = 0x233347;
pub const EDGE: u32 = 0x293948;
pub const HOVER: u32 = 0x293e52;
pub const ACTIVE: u32 = 0x183b3b;
pub const MINT: u32 = 0x57dec0;
pub const DIM: u32 = 0x99adc2;
pub const BLUE: u32 = 0x76bcff;
pub const RED: u32 = 0xff9093;
pub const FG: u32 = 0xe5edf6;

pub fn muted<A>(s: impl Into<String>) -> Node<A> {
    text(s).color(DIM).font(12.)
}
pub fn rule<A>() -> Node<A> {
    col([]).height(1.).bg(EDGE)
}
pub fn button<A>(glyph: &'static str, label: &str, action: A) -> Node<A> {
    let mut b = row([])
        .center()
        .height(33.)
        .gap(7.)
        .font(13.)
        .pad(10., 0.)
        .radius(7.)
        .bg(FILL)
        .hover(HOVER)
        .click(action);
    if !glyph.is_empty() {
        b = b.child(icon(glyph, 15.))
    }
    if !label.is_empty() {
        b = b.child(text(label))
    }
    b
}
pub fn search<A>(key: &'static str, query: &str, action: A) -> Node<A> {
    row([
        icon("search", 16.).color(DIM),
        input(key, query, "Search", action).flex(),
    ])
    .gap(6.)
    .border(EDGE)
    .pad(10., 0.)
    .height(34.)
    .radius(8.)
    .bg(BG)
}
pub fn badge<A>(label: &str, color: u32) -> Node<A> {
    row([
        col([]).width(7.).height(7.).radius(4.).bg(color),
        text(label),
    ])
    .gap(7.)
    .color(color)
    .font(13.)
}
pub fn metric<A>(label: &str, reading: &str, points: Vec<f32>, color: u32) -> Node<A> {
    let mut card = col([row([
        muted(label).flex(),
        text(reading).color(color).bold(),
    ])])
    .gap(7.);
    if points.len() > 1 {
        card = card.child(area(points, color).height(58.))
    }
    card
}
pub fn log_view<A>(lines: impl IntoIterator<Item = String>) -> Node<A> {
    col(lines
        .into_iter()
        .map(|l| text(l).wrap().mono().font(12.).color(0xc3d5e6)))
    .gap(6.)
    .scroll("log-view")
}
