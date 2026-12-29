use super::*;
pub(super) const BG: u32 = 0x101b27;
pub(super) const RAIL: u32 = 0x141f2d;
pub(super) const PANEL: u32 = 0x1b2939;
pub(super) const BAR: u32 = 0x0d1722;
pub(super) const FILL: u32 = 0x243549;
pub(super) const HOVER: u32 = 0x273c50;
pub(super) const EDGE: u32 = 0x293948;
pub(super) const DIM: u32 = 0x99adc2;
pub(super) const FG: u32 = 0xe5edf6;
pub(super) const MINT: u32 = 0x57dec0;
pub(super) const ACTIVE: u32 = 0x183b3b;
pub(super) const BLUE: u32 = 0x76bcff;
pub(super) const RED: u32 = 0xff9093;

pub(super) fn rule() -> View {
    col([]).height(1.).bg(EDGE)
}
pub(super) fn divider(h: f32) -> View {
    col([]).width(1.).height(h).bg(EDGE)
}
pub(super) fn small(s: impl Into<String>) -> View {
    text(s).font(12.).color(DIM)
}
pub(super) fn dot(on: bool) -> View {
    let d = col([]).width(7.).height(7.).radius(4.);
    if on { d.bg(MINT) } else { d.border(DIM) }
}
pub(super) fn button(k: &'static str, t: impl Into<String>, a: Action) -> View {
    let label = t.into();
    let mut b = row([])
        .center()
        .height(32.)
        .gap(7.)
        .font(13.)
        .pad(10., 0.)
        .radius(7.)
        .hover(HOVER)
        .click(a);
    if !k.is_empty() {
        b = b.child(icon(k, 16.))
    }
    if !label.is_empty() {
        b = b.child(text(label))
    }
    b
}
pub(super) fn ib(k: &'static str, a: Action) -> View {
    button(k, "", a).pad(0., 0.).width(31.).color(DIM)
}
pub(super) fn nav(k: &'static str, t: impl Into<String>, a: Action, chosen: bool) -> View {
    let v = row([icon(k, 17.), text(t).flex()])
        .height(40.)
        .gap(10.)
        .pad(11., 0.)
        .radius(8.)
        .hover(HOVER)
        .click(a);
    if chosen {
        v.bg(ACTIVE).color(MINT)
    } else {
        v.color(0xb6c6d6)
    }
}
pub(super) fn search(key: &'static str, value: &str, hint: &'static str, a: Action) -> View {
    row([
        icon("search", 16.).color(DIM),
        input(key, value, hint, a).flex(),
    ])
    .gap(5.)
    .height(35.)
    .pad(10., 0.)
    .radius(8.)
    .bg(BG)
    .border(0x324458)
}
pub(super) fn logo(r: &Container, large: bool) -> View {
    let side = if large { 42. } else { 32. };
    let mix = |n: u32| (((r.color >> n) & 255) * 13 + ((0x152131u32 >> n) & 255) * 87) / 100;
    let bg = mix(16) << 16 | mix(8) << 8 | mix(0);
    row([icon(r.icon, side * 0.64)])
        .center()
        .width(side)
        .height(side)
        .color(r.color)
        .bg(bg)
        .radius(9.)
}
pub(super) fn status(r: &Container) -> View {
    row([
        dot(r.running),
        text(if r.running { "Running" } else { "Stopped" }),
    ])
    .gap(7.)
    .color(if r.running { MINT } else { DIM })
    .font(13.)
}
pub(super) fn section(s: &str) -> View {
    text(s).bold().font(14.)
}
