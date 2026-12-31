//! Os blocos do HUD: tamanho, lugar padrão e desenho de cada um. Medidas em pixels, com o bloco começando em (0, 0).
use crate::{
    damage::{HEAVY, OPTIONAL, REQUIRED},
    gpu::{Align::{self, *}, Color, Font, Gpu, Rect, rect},
    hud::{Hud, clock, lap_time, signed},
    lang,
    logic::{CAR_M, Frame, Row, nearness},
    options::{get, on},
    pit,
    style::*,
    track::smooth,
};
use std::f32::consts::TAU;
use windows::core::Result;

/// O nome que aparece no Settings está em lang.rs, na mesma ordem; o que se ajusta em cada um, em options.rs.
pub struct Block {
    pub id: &'static str,
    pub on: bool,                // já vem ligado
    pub glass: bool,             // tem painel de fundo
    pub size: fn() -> (f32, f32), // muda com as opções
    pub still: Draw,             // muda devagar: refeito 10 vezes por segundo
    pub live: Draw,              // muda a cada quadro
}
type Draw = fn(&mut Gpu, &Hud) -> Result<()>;
const NONE: Draw = |_, _| Ok(());

pub const BLOCKS: [Block; 14] = [
    Block { id: "radar", on: true, glass: false, size: || (150.0, 300.0), still: NONE, live: radar },
    Block { id: "standings", on: true, glass: true, size: standings_size, still: standings, live: NONE },
    Block { id: "delta", on: true, glass: true, size: delta_size, still: delta_base, live: delta },
    Block { id: "times", on: true, glass: true, size: times_size, still: times_base, live: times },
    Block { id: "relative", on: true, glass: true, size: relative_size, still: relative, live: NONE },
    Block { id: "pedals", on: true, glass: true, size: pedals_size, still: pedals_base, live: pedals },
    Block { id: "cluster", on: true, glass: true, size: cluster_size, still: cluster_base, live: cluster },
    Block { id: "map", on: true, glass: false, size: || (240.0, 240.0), still: map, live: NONE },
    Block { id: "fuel", on: false, glass: true, size: fuel_size, still: fuel, live: NONE },
    Block { id: "laps", on: false, glass: true, size: laps_size, still: laps, live: NONE },
    Block { id: "weather", on: false, glass: true, size: weather_size, still: weather, live: NONE },
    Block { id: "session", on: false, glass: true, size: session_size, still: session, live: NONE },
    Block { id: "pit", on: true, glass: true, size: pit_size, still: pit, live: NONE },
    Block { id: "damage", on: true, glass: true, size: || (150.0, 186.0), still: damage, live: NONE },
];

pub fn size(i: usize) -> (f32, f32) {
    (BLOCKS[i].size)()
}

const GAP: f32 = 24.0;
pub fn default_place(i: usize, w: f32, h: f32) -> (f32, f32) {
    let (id, mine) = (BLOCKS[i].id, size(i));
    let size = |id: &str| BLOCKS.iter().find(|b| b.id == id).map_or((0.0, 0.0), |b| (b.size)());
    let (center, right, bottom) = ((w - mine.0) / 2.0, w - mine.0 - GAP, h - mine.1 - GAP);
    let pedals = (w - size("cluster").0 - size("pedals").0 - GAP * 1.5, h - size("pedals").1 - GAP);
    let (left_2, right_2) = (GAP * 2.0 + size("standings").1, GAP * 2.0 + size("times").1);
    match id {
        "radar" => (center, h * 0.18),
        "delta" => (center, h * 0.08),
        "damage" => (GAP * 2.0 + size("standings").0, GAP),
        "pit" => ((w + size("delta").0) / 2.0 + GAP, h * 0.08),
        "times" => (right, GAP),
        "map" => (right, right_2),
        "laps" => (right, right_2 + size("map").1 + GAP),
        "relative" => (GAP, bottom),
        "session" => (GAP, left_2),
        "weather" => (GAP, left_2 + size("session").1 + GAP),
        "pedals" => pedals,
        "fuel" => (pedals.0, pedals.1 - GAP - mine.1),
        "cluster" => (right, bottom),
        _ => (GAP, GAP),
    }
}

// ---------- unidades ----------
/// O nome da unidade e quanto dela vale 1 m/s.
fn speed() -> (&'static str, f64) {
    if on("all.units") { ("mph", 2.236936) } else { ("km/h", 3.6) }
}
/// O nome da unidade e quanto dela vale 1 litro.
fn volume() -> (&'static str, f64) {
    if on("all.units") { ("gal", 0.264172) } else { ("L", 1.0) }
}
fn degrees(c: f64) -> String {
    if on("all.units") { format!("{:.0} °F", c * 1.8 + 32.0) } else { format!("{c:.0} °C") }
}

fn good_if(ok: bool) -> Color {
    if ok { GOOD } else { BAD }
}

// ---------- radar ----------
/// Carro, só quem está ao lado, que é quando o spotter diz onde ele está. De quem vem à frente ou atrás não se sabe o
/// lado: aquela ponta acende, do amarelo ao vermelho quanto mais perto. Sem ninguém no alcance não há radar na tela.
fn radar(g: &mut Gpu, hud: &Hud) -> Result<()> {
    const LANE: f32 = 26.0;
    let (r, alert, range, px) = (&hud.radar, on("radar.alert"), get("radar.range") as f64, 7.0); // px: pixels por metro
    let (cx, cy, w, h) = (75.0, 150.0, 7.0, CAR_M as f32 / 2.0 * px + 1.4); // meu carro: centro e meia medida
    let ends = [-1.0, 1.0].map(|down| {
        let (near, part) = if alert && on("radar.ahead") { r.close(-down as f64, range) } else { (0.0, 0.0) };
        let (c, a) = heat(near as f32);
        (down, c, a * part as f32)
    });
    let cars: Vec<_> = r.cars.iter().filter(|c| c.shown > 0.0).map(|c| (cx + c.lane as f32 * LANE, cy - c.d as f32 * px, c.shown as f32, nearness(c.d, range) as f32)).collect();
    // Há alguém ao lado, mas não se sabe quem: o vermelho fica ali, sem carro.
    let unknown = [(r.left, -1), (r.right, 1)].into_iter().filter(|(n, side)| *n > 0 && !r.cars.iter().any(|c| c.beside && c.lane * side > 0));
    let sides: Vec<_> = cars.iter().copied().chain(unknown.map(|(_, side)| (cx + side as f32 * LANE, cy, 1.0, 1.0))).filter(|_| alert).collect();
    let most = ends.iter().map(|e| e.2).chain(cars.iter().chain(&sides).map(|c| c.2)).fold(0.0, f32::max);
    if most == 0.0 {
        return Ok(());
    }
    for (down, c, a) in ends {
        // Larga e baixa: é uma área, não o lugar do carro.
        g.glow(rect(cx - 58.0, cy + down * (h + 24.0) - 30.0, 116.0, 60.0), (c, a))?;
    }
    for &(x, y, a, near) in &sides {
        // Mais forte quanto mais emparelhado.
        g.glow(rect(x - 34.0, y - 52.0, 68.0, 104.0), (heat(near).0, a * (1.25 - (y - cy).abs() / px / 7.0).clamp(0.55, 1.0)))?;
    }
    let car = |g: &mut Gpu, x: f32, y: f32, c: u32, a: f32| -> Result<()> {
        g.fill(rect(x - w - 1.5, y - h - 1.0, w * 2.0 + 3.0, h * 2.0 + 3.5), 5.0, (0, 0.45 * a))?;
        g.fill(rect(x - w, y - h, w * 2.0, h * 2.0), 3.5, (c, a))
    };
    for (x, y, a, _) in cars {
        car(g, x, y, WHITE.0, a)?;
    }
    car(g, cx, cy, 0x2fd10a, (most / FIRST).min(1.0)) // entra e sai junto com o aviso
}

const FIRST: f32 = 0.7; // a força do amarelo quando aparece
/// A cor e a força do aviso para quem está a esta proximidade (0 a 1): entra amarelo e chega ao vermelho.
fn heat(near: f32) -> Color {
    let part = (near * 16.0).round() / 16.0; // poucos tons: cada cor guarda um pincel
    let tint = |far: f32, close: f32| (far + (close - far) * part).round() as u32;
    let rgb = tint(255.0, 240.0) << 16 | tint(208.0, 35.0) << 8 | tint(32.0, 24.0);
    (rgb, (near * 8.0).min(1.0) * (FIRST + (1.0 - FIRST) * near))
}

// ---------- tabelas ----------
const ROW: f32 = 26.0;

type Cell = (String, Font, Color);

/// Largura de cada coluna, zero para as desligadas. O nome, na segunda, fica com o que faltar para a largura mínima.
fn columns(min: f32, all: &[(f32, bool)]) -> Vec<f32> {
    let mut widths: Vec<f32> = all.iter().map(|(w, on)| if *on { *w } else { 0.0 }).collect();
    widths[1] += (min - widths.iter().sum::<f32>()).max(0.0);
    widths
}

/// Larguras das colunas. A primeira é o número, a segunda fica alinhada à esquerda. A minha linha é a única em relevo.
fn table(g: &mut Gpu, y: f32, row: f32, widths: &[f32], rows: &[(bool, Vec<Cell>)]) -> Result<()> {
    let last = widths.iter().rposition(|w| *w > 0.0);
    for (n, (me, cells)) in rows.iter().enumerate() {
        let (top, mut x) = (y + n as f32 * row, 0.0);
        if *me {
            raised(g, rect(5.0, top + 0.5, widths.iter().sum::<f32>() - 10.0, row - 1.0), 4.0)?;
        }
        for (i, (text, font, ink)) in cells.iter().enumerate() {
            match i {
                _ if widths[i] == 0.0 => {}
                0 if *me && !text.is_empty() => tag(g, rect(8.0, top + 3.5, 25.0, row - 7.0), 3.0, text)?,
                0 => g.text(text, rect(8.0, top, 25.0, row), *font, Center, *ink)?,
                1 => g.text(text, rect(x + 4.0, top, widths[i] - 8.0, row), *font, Left, *ink)?,
                _ => g.text(text, rect(x + 4.0, top, widths[i] - if Some(i) == last { 18.0 } else { 8.0 }, row), *font, Right, *ink)?,
            }
            x += widths[i];
        }
    }
    Ok(())
}

/// Letra e cor de uma linha: eu em destaque, quem está no box apagado.
fn driver(hud: &Hud, r: &Row, (font, ink): (Font, Color)) -> (String, Font, Color) {
    (r.name.clone(), font, if hud.fastest.has(r.id) { FASTEST } else { ink })
}

fn voice(r: &Row, ink: Color) -> (Font, Color) {
    match r {
        _ if r.me => (BOLD, WHITE),
        _ if r.pit => (TEXT, FAINT),
        _ => (TEXT, ink),
    }
}

fn position(r: &Row) -> Cell {
    (if r.pos > 0 { r.pos.to_string() } else { String::new() }, TEXT, if r.pit { FAINT } else { DIM })
}

fn standings_columns() -> Vec<f32> {
    columns(356.0, &[(38.0, true), (142.0, true), (32.0, on("standings.gained")), (56.0, on("standings.gap")), (46.0, on("standings.ir")), (88.0, on("standings.time"))])
}
fn standings_size() -> (f32, f32) {
    (standings_columns().iter().sum(), 64.0 + get("standings.shown") * ROW)
}

fn standings(g: &mut Gpu, hud: &Hud) -> Result<()> {
    let (w, widths) = (lang::t(), standings_columns());
    let width: f32 = widths.iter().sum();
    let rows = hud.standings.iter().map(|r| {
        let (font, ink) = voice(r, SOFT);
        let gap = match r.gap {
            None => String::new(),
            Some(gap) if r.laps == 0 => signed(gap, 1),
            _ => format!("{} L", signed(r.laps as f64, 0)),
        };
        let gain = match r.gain {
            Some(n) if n != 0 => (signed(n as f64, 0), SMALL, good_if(n > 0)),
            _ => (String::new(), SMALL, DIM),
        };
        (r.me, vec![position(r), driver(hud, r, (font, ink)), gain, (gap, font, ink), (thousands(r.ir as f64), SMALL, if r.pit { FAINT } else { DIM }), (lap_time(r.time), font, ink)])
    });
    let rows: Vec<_> = rows.collect();
    panel(g, rect(0.0, 0.0, width, 58.0 + rows.len() as f32 * ROW + 6.0))?;
    g.text(&hud.title, rect(14.0, 4.0, 112.0, 32.0), BOLD, Left, WHITE)?;
    g.text(&hud.progress, rect(126.0, 4.0, width - 254.0, 32.0), TEXT, Center, WHITE)?;
    match hud.flag {
        Some(f) => {
            let r = rect(width - 124.0, 9.0, 112.0, 22.0);
            g.fill(r, 3.0, (f.bg, 1.0))?;
            g.text(w.flags[f.kind], rect(r.x + 4.0, r.y, r.w - 8.0, r.h), BOLD, Center, (f.fg, 1.0))?;
        }
        None => {
            let (count, ink) = incidents(hud);
            g.text(&format!("{count}x"), rect(width - 118.0, 4.0, 104.0, 32.0), TEXT, Right, ink)?;
        }
    }
    g.text(w.driver, rect(42.0, 36.0, widths[1] - 8.0, 20.0), SMALL, Left, DIM)?;
    let last = widths.iter().rposition(|w| *w > 0.0);
    for (i, name) in [(3, w.gap), (4, "iR"), (5, if hud.race { w.last } else { w.best })] {
        if widths[i] > 0.0 {
            let x: f32 = widths[..i].iter().sum();
            g.text(name, rect(x, 36.0, widths[i] - if Some(i) == last { 14.0 } else { 4.0 }, 20.0), SMALL, Right, DIM)?;
        }
    }
    table(g, 58.0, ROW, &widths, &rows)
}

/// Meus incidentes contra o limite, e a cor de quem está chegando perto dele.
fn incidents(hud: &Hud) -> (String, Color) {
    let (n, limit) = (hud.frame.incidents, hud.incident_limit);
    match n as f32 / limit.max(1) as f32 {
        _ if limit <= 0 => (n.to_string(), WHITE),
        0.8.. => (format!("{n}/{limit}"), BAD),
        0.5.. => (format!("{n}/{limit}"), WARN),
        _ => (format!("{n}/{limit}"), WHITE),
    }
}

fn relative_columns() -> Vec<f32> {
    columns(316.0, &[(38.0, true), (158.0, true), (46.0, on("relative.ir")), (82.0, on("relative.last")), (74.0, true)])
}
fn relative_size() -> (f32, f32) {
    (relative_columns().iter().sum(), (get("relative.side") * 2.0 + 1.0) * ROW + 12.0)
}

fn relative(g: &mut Gpu, hud: &Hud) -> Result<()> {
    let (w, widths) = (lang::t(), relative_columns());
    let rows = hud.relative.iter().map(|r| {
        let (font, ink) = voice(r, match r.laps { ..0 => LAPPED, 1.. => LAPPING, 0 => SOFT });
        let gap = match r.gap {
            _ if r.me => String::new(),
            _ if r.pit => w.pit.into(),
            gap => signed(gap.unwrap_or(0.0), 1),
        };
        (r.me, vec![position(r), driver(hud, r, (font, ink)), (thousands(r.ir as f64), SMALL, if r.pit { FAINT } else { DIM }), (lap_time(r.time), font, ink), (gap, font, ink)])
    });
    let rows: Vec<_> = rows.collect();
    panel(g, rect(0.0, 0.0, widths.iter().sum(), rows.len() as f32 * ROW + 12.0))?;
    table(g, 6.0, ROW, &widths, &rows)
}

const LAPPED: Color = (0x2ea6ff, 1.0);
const CLUTCH: Color = LAPPED;
const LAPPING: Color = (0xff7360, 1.0);

/// Sem casa decimal a partir de 100, para caber no painel.
fn short(n: f64) -> String {
    if n < 100.0 { format!("{n:.1}") } else { format!("{n:.0}") }
}

fn thousands(n: f64) -> String {
    match n {
        ..1.0 => String::new(),
        ..1000.0 => format!("{n:.0}"),
        _ => format!("{:.1}k", n / 1000.0),
    }
}

fn laps_size() -> (f32, f32) {
    (if on("laps.incidents") { 256.0 } else { 212.0 }, get("laps.shown") * 24.0 + 12.0)
}

/// As últimas voltas, com a diferença para a melhor e os incidentes de cada uma.
fn laps(g: &mut Gpu, hud: &Hud) -> Result<()> {
    let (best, n, width) = (hud.frame.best, hud.laps.list.len().min(get("laps.shown") as usize), laps_size().0);
    if n == 0 {
        return Ok(()); // sem volta completa, uma caixa vazia só atrapalha
    }
    panel(g, rect(0.0, 0.0, width, n as f32 * 24.0 + 12.0))?;
    let rows = hud.laps.list.iter().take(n).map(|l| {
        let diff = l.time - best;
        let mine = best > 0.0 && diff < 0.0005;
        let gap = if best > 0.0 && !mine { signed(diff, 2) } else { String::new() };
        let count = if l.incidents > 0 { format!("{}x", l.incidents) } else { String::new() };
        (false, vec![(l.number.to_string(), TEXT, DIM), (lap_time(l.time), TEXT, if mine { GOOD } else { WHITE }), (gap, TEXT, SOFT), (count, TEXT, WARN)])
    });
    table(g, 6.0, 24.0, &columns(width, &[(42.0, true), (90.0, true), (66.0, true), (58.0, on("laps.incidents"))]), &rows.collect::<Vec<_>>())
}

// ---------- delta e tempos ----------
const BAR: f32 = 30.0;
const NUMBER: f32 = 36.0;

fn delta_size() -> (f32, f32) {
    ([280.0, 400.0, 520.0][get("delta.length") as usize], if get("delta.number") == 2.0 { BAR } else { BAR + 4.0 + NUMBER })
}
fn delta_bar() -> Rect {
    rect(0.0, if get("delta.number") == 1.0 { NUMBER + 4.0 } else { 0.0 }, delta_size().0, BAR)
}

/// A pílula esticada. Por dentro, uma régua de pontinhos que a barra vai cobrindo.
fn delta_base(g: &mut Gpu, hud: &Hud) -> Result<()> {
    let r = delta_bar();
    pill(g, r)?;
    g.fill(rect(r.x + 4.0, r.y + 4.0, r.w - 8.0, r.h - 8.0), r.h / 2.0 - 4.0, (0, 0.5))?;
    if hud.delta.is_none() {
        return g.text(lang::t().wait, rect(r.x + 14.0, r.y, r.w - 28.0, r.h), SMALL, Center, SOFT);
    }
    let (center, half) = (r.w / 2.0, r.w / 2.0 - 14.0);
    for i in 1..=10 {
        let x = half * i as f32 / 10.0;
        let c = (0xffffff, if i % 5 == 0 { 0.5 } else { 0.18 });
        g.dot(center - x, r.y + r.h / 2.0, 1.4, c)?;
        g.dot(center + x, r.y + r.h / 2.0, 1.4, c)?;
    }
    Ok(())
}

/// Ganhando, enche de verde para a direita; perdendo, de vermelho para a esquerda. O número acompanha a ponta.
fn delta(g: &mut Gpu, hud: &Hud) -> Result<()> {
    let (Some(d), r) = (hud.delta, delta_bar()) else { return Ok(()) };
    let (center, full) = (r.w / 2.0, get("delta.full"));
    let inner = rect(r.x + 4.0, r.y + 4.0, r.w - 8.0, r.h - 8.0);
    let len = (d.abs() as f32 / full).min(1.0) * inner.w / 2.0;
    let (from, tip) = if d < 0.0 { (center, center + len) } else { (center - len, center - len) };
    let face = if d < 0.0 { ((0x62e09c, 1.0), (0x2fae68, 1.0)) } else { ((0xff7d70, 1.0), (0xd93c30, 1.0)) };
    g.clip(rect(from, r.y, len, r.h), |g| g.fill(inner, inner.h / 2.0, face))?;
    g.fill(rect(center - 1.0, inner.y, 2.0, inner.h), 0.0, WHITE)?;
    let above = match get("delta.number") {
        2.0 => return Ok(()),
        n => n == 1.0,
    };
    let digits = get("delta.decimals");
    let w = 76.0 + digits * 14.0;
    let x = (tip - w / 2.0).clamp(0.0, r.w - w);
    let number = rect(x, if above { 0.0 } else { BAR + 4.0 }, w, NUMBER);
    pill(g, number)?;
    g.text(&signed(d, digits as usize), number, Font(21, 700), Center, good_if(d <= 0.0))
}

fn times(g: &mut Gpu, hud: &Hud) -> Result<()> {
    g.text(&lap_time(hud.frame.current), rect(14.0, 5.0, 228.0, 38.0), Font(30, 700), Right, WHITE)
}

/// Onde começam os setores, e o tamanho do bloco com eles.
fn times_size() -> (f32, f32) {
    let y = 43.0 + (on("times.last") as i32 + on("times.best") as i32) as f32 * 22.0;
    (256.0, y + if on("times.sectors") { 39.0 } else { 7.0 })
}

fn times_base(g: &mut Gpu, hud: &Hud) -> Result<()> {
    let (t, w, (width, height)) = (&hud.frame, lang::t(), times_size());
    panel(g, rect(0.0, 0.0, width, height))?;
    let mut y = 43.0;
    for (id, name, value, ink) in [("times.last", w.last, t.last, WHITE), ("times.best", w.best, t.best, GOOD)] {
        if on(id) {
            pair(g, rect(14.0, y, 228.0, 22.0), name, &lap_time(value), TEXT, ink)?;
            y += 22.0;
        }
    }
    let n = if on("times.sectors") { hud.sector_count } else { 0 };
    let w = (228.0 - 6.0 * (n.max(1) - 1) as f32) / n.max(1) as f32;
    for i in 0..n {
        let x = 14.0 + i as f32 * (w + 6.0);
        let done = hud.sectors.last.get(&i).filter(|_| i != hud.sectors.idx);
        let (ink, text, voice) = match done {
            None => ((0xffffff, if i == hud.sectors.idx { 0.7 } else { 0.16 }), format!("S{}", i + 1), if i == hud.sectors.idx { WHITE } else { DIM }),
            Some(s) => (good_if(s.diff.is_none_or(|d| d <= 0.0)), s.diff.map_or(format!("{:.1}", s.time), |d| signed(d, 2)), WHITE),
        };
        g.fill(rect(x, y + 8.0, w, 3.0), 1.5, ink)?;
        g.text(&text, rect(x, y + 13.0, w, 20.0), SMALL, Left, voice)?;
    }
    Ok(())
}

// ---------- pedais e painel ----------
const GRAPH: Rect = rect(10.0, 10.0, 174.0, 96.0);

/// O que cada barra mostra, a cor e onde ela começa.
fn pedal_bars(t: &Frame) -> impl Iterator<Item = (f64, Color, f32)> {
    let x = if on("pedals.graph") { 191.0 } else { 12.0 };
    let bars = [(t.clutch, CLUTCH), (t.brake, BAD), (t.throttle, GOOD)];
    bars.into_iter().skip(!on("pedals.clutch") as usize).zip(0..).map(move |((value, ink), i)| (value, ink, x + i as f32 * 17.0))
}
fn pedals_size() -> (f32, f32) {
    (pedal_bars(&Frame::default()).last().map_or(0.0, |(_, _, x)| x + 24.0), 116.0)
}

fn pedals_base(g: &mut Gpu, hud: &Hud) -> Result<()> {
    panel(g, rect(0.0, 0.0, pedals_size().0, 116.0))?;
    if on("pedals.graph") {
        well(g, GRAPH, 3.0)?;
    }
    pedal_bars(&hud.frame).try_for_each(|(_, _, x)| well(g, rect(x, 10.0, 12.0, 96.0), 3.0))
}

fn pedals(g: &mut Gpu, hud: &Hud) -> Result<()> {
    if on("pedals.graph") {
        // Tempo maior no mesmo espaço: um ponto a cada tantos quadros, sempre os mesmos, para a linha não tremer.
        let (every, n) = ((get("pedals.span") / 3.0) as usize, hud.trace.len());
        for (pick, ink) in [((|p| p.0) as fn(&(f32, f32)) -> f32, GOOD), (|p| p.1, BAD)] {
            let line: Vec<_> = hud.trace.iter().enumerate()
                .filter(|(i, _)| (hud.count - n + i).is_multiple_of(every))
                .map(|(i, p)| (181.0 - (n - 1 - i) as f32 / every as f32, 102.5 - pick(p) * 89.0))
                .filter(|p| p.0 >= 12.0)
                .collect();
            g.polyline(&line, 2.0, ink)?;
        }
    }
    for (value, ink, x) in pedal_bars(&hud.frame) {
        let h = 96.0 * value.clamp(0.0, 1.0) as f32;
        bar(g, rect(x, 106.0 - h, 12.0, h), 3.0, ink)?;
    }
    Ok(())
}

const RING: f32 = 46.0;
const FUEL_W: f32 = 136.0;
fn cluster_width() -> f32 {
    252.0 + if on("cluster.fuel") { FUEL_W } else { 0.0 }
}
/// Em replay o combustível sai do desenho: quanto o painel encolhe, e quanto anda para continuar encostado no mesmo lado da tela.
fn missing(g: &Gpu) -> (f32, f32) {
    let less = if g.no_fuel && on("cluster.fuel") { FUEL_W } else { 0.0 };
    (less, less * (g.side + 1.0) / 2.0)
}
/// A pílula tem a outra ponta redonda também: um pouco mais comprida, para a curva não cortar o que está escrito.
fn cluster_size() -> (f32, f32) {
    (cluster_width() + if on("cluster.shape") { 24.0 } else { 0.0 }, 116.0)
}
/// Na forma automática, a ponta reta fica virada para a borda da tela: à esquerda, o mostrador passa para a direita.
fn turned(g: &Gpu) -> bool {
    g.side < 0.0 && !on("cluster.shape")
}
/// O lugar de r, trocado de lado quando o painel vira. Só o lugar: o que está escrito continua se lendo igual.
fn side(g: &Gpu, r: Rect) -> Rect {
    let (less, by) = missing(g);
    rect(if turned(g) { cluster_width() - less - r.x - r.w } else { r.x + by }, r.y, r.w, r.h)
}
fn dial(g: &Gpu) -> (f32, f32) {
    (side(g, rect(58.0, 0.0, 0.0, 0.0)).x, 58.0)
}
/// Centro e raio de cada luz de troca. Acendem sempre da esquerda para a direita.
fn light(g: &Gpu, i: usize) -> (f32, f32) {
    let step = (cluster_width() - missing(g).0 - 149.3) / 11.0;
    let i = if turned(g) { 11 - i } else { i };
    (side(g, rect(131.0 + i as f32 * step, 0.0, 0.0, 0.0)).x, (step * 0.36).min(5.0))
}
/// A velocidade fica encostada no mostrador.
fn by_dial(g: &Gpu) -> Align {
    if turned(g) { Right } else { Left }
}
/// Sem as luzes, o resto sobe para o meio.
fn cluster_top() -> f32 {
    if on("cluster.lights") { 0.0 } else { -10.0 }
}

fn cluster_base(g: &mut Gpu, hud: &Hud) -> Result<()> {
    let (t, w, Some(shift)) = (&hud.frame, lang::t(), hud.shift) else { return Ok(()) };
    // Fundo vermelho parado e só as luzes piscando: área grande de vermelho piscando rápido é risco para quem tem fotossensibilidade.
    let red = shift.flash && on("cluster.red");
    if red {
        g.glass = 1.0; // é um aviso: aparece mesmo com o fundo transparente
    }
    let face = if red { ((0xc62a20, 0.94), (0xa81d15, 0.94)) } else { FACE };
    let corners = if on("cluster.shape") { [58.0; 4] } else if turned(g) { [RADIUS, 58.0, 58.0, RADIUS] } else { [58.0, RADIUS, RADIUS, 58.0] };
    let (less, by) = missing(g);
    plate(g, rect(by, 0.0, cluster_size().0 - less, 116.0), corners, face)?;
    let (x, y) = dial(g);
    g.ring((x, y), RING, 1.0, 5.0, (0, 0.45))?;
    g.dot(x, y + 1.5, 37.0, (0, 0.4))?;
    g.dot(x, y, 37.0, (0x2b2d30, 1.0))?;
    for i in 0..if on("cluster.lights") { 12 } else { 0 } {
        let (x, r) = light(g, i);
        g.dot(x, 20.0, r, (0, 0.45))?;
    }
    let (dim, top) = (if red { WHITE } else { DIM }, cluster_top());
    let unit = side(g, rect(127.0, 80.0 + top, 90.0, 20.0));
    g.text(speed().0, unit, SMALL, by_dial(g), dim)?;
    if !on("cluster.fuel") || g.no_fuel {
        return Ok(());
    }

    let ink = if hud.fuel_laps.is_some_and(|l| l < 2.0) { BAD } else { WHITE };
    let or_dash = |v: Option<f64>, f: fn(f64) -> String| v.map_or("–".into(), f);
    let (unit, k) = volume();
    for (y, name, value, ink) in [
        (35.0, w.fuel, format!("{} {unit}", short(t.fuel * k)), ink),
        (58.0, w.laps, or_dash(hud.fuel_laps, short), ink),
        (81.0, w.finish, or_dash(hud.fuel_margin.map(|m| m * k), |v| signed(v, if v.abs() < 100.0 { 1 } else { 0 })), hud.fuel_margin.map_or(WHITE, |m| good_if(m >= 0.0))),
    ] {
        let r = side(g, rect(246.0, y + top, 128.0, 23.0));
        let used = g.write(&value, r, BOLD, Right, if red { WHITE } else { ink })?;
        g.text(name, rect(r.x, r.y, 122.0 - used, 23.0), SMALL, Left, dim)?;
    }
    Ok(())
}

fn cluster(g: &mut Gpu, hud: &Hud) -> Result<()> {
    let (t, Some(shift)) = (&hud.frame, hud.shift) else { return Ok(()) };
    let rev = match shift.lights { _ if shift.flash => WHITE, 10.. => BAD, 1.. => WARN, _ => WHITE };
    let (x, y) = dial(g);
    g.ring((x, y), RING, shift.pct as f32, 5.0, rev)?;
    let gear = match t.gear { ..0 => "R".into(), 0 => "N".into(), n => n.to_string() };
    g.text(&gear, rect(x - 50.0, 7.0, 100.0, 100.0), Font(48, 750), Center, WHITE)?;
    let blink = shift.flash && (t.time * 7.0) as i64 % 2 == 0;
    for i in 0..if blink || !on("cluster.lights") { 0 } else { shift.lights } {
        let (x, r) = light(g, i);
        g.dot(x, 20.0, r, match i { _ if shift.flash => WHITE, 0..6 => GOOD, 6..10 => WARN, _ => BAD })?;
    }
    let number = side(g, rect(125.0, 34.0 + cluster_top(), 112.0, 48.0));
    g.text(&format!("{:.0}", t.speed * speed().1), number, Font(42, 700), by_dial(g), WHITE)
}

// ---------- extras ----------
/// O traçado aparece sozinho depois da primeira volta completa; até lá, um círculo com todos na ordem certa.
fn map(g: &mut Gpu, hud: &Hud) -> Result<()> {
    const SIZE: f32 = 212.0;
    let line = [2.0, 3.0, 5.5][get("map.line") as usize];
    let zoom: f32 = [0.75, 1.0, 1.4][get("map.cars") as usize];
    let known = !hud.map.shape.is_empty();
    let place = |(x, y): (f32, f32)| (120.0 + x * SIZE, 120.0 + y * SIZE);
    let at = |pct: f64| {
        let (sin, cos) = (pct as f32 * TAU).sin_cos();
        place(if known { hud.map.point(pct) } else { (sin * 0.42, -cos * 0.42) })
    };
    let road: Vec<_> = if known { hud.map.shape.iter().map(|p| place(*p)).collect() } else { (0..90).map(|i| at(i as f64 / 90.0)).collect() };
    let pit: Vec<_> = hud.map.pit.iter().map(|p| place(*p)).collect();
    let thin = 1.0 + line * 0.4;
    g.lines(&road, true, &[(8.0 + line, (0, 0.22))])?;
    g.lines(&pit, false, &[(3.0 + thin, (0x141516, 0.9)), (thin, (0xb9bdc2, 1.0))])?;
    g.lines(&road, true, &[(5.0 + line, (0x141516, 0.9)), (line, (0xe4e6e8, 1.0))])?;
    // linha de chegada, atravessada na pista
    let (a, b) = (at(0.998), at(0.002));
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = dx.hypot(dy).max(0.001);
    let (nx, ny, p) = (-dy / len * 7.0, dx / len * 7.0, at(0.0));
    for (width, c) in [(5.0, (0x141516, 1.0)), (2.5, WHITE)] {
        g.line((p.0 - nx, p.1 - ny), (p.0 + nx, p.1 + ny), width, c)?;
    }
    for d in hud.dots.iter().filter(|d| d.me || !d.pit || on("map.pit")) {
        let (x, y) = hud.map.pit_point(d.pct).filter(|_| d.pit).map_or_else(|| at(d.pct), place);
        if d.me {
            let r = 10.5 * zoom.max(0.9); // o número precisa caber
            g.dot(x, y, r + 2.0, (0x141516, 1.0))?;
            tag(g, rect(x - r, y - r, r * 2.0, r * 2.0), r, &if d.pos > 0 { d.pos.to_string() } else { String::new() })?;
            continue;
        }
        let (c, r) = match d.laps {
            _ if d.pit => (FAINT, 3.0),
            ..0 => (LAPPED, 4.5),
            1.. => (LAPPING, 4.5),
            0 => ((0xb4b7bb, 1.0), 4.5),
        };
        let numbered = on("map.numbers") && d.pos > 0;
        let r = if numbered { 8.0 * zoom.max(0.9) } else { r * zoom };
        g.dot(x, y, r + 2.0, (0x141516, 1.0))?;
        g.dot(x, y, r, c)?;
        if numbered {
            g.text(&d.pos.to_string(), rect(x - 12.0, y - 10.0, 24.0, 20.0), Font(11, 700), Center, INK)?;
        }
    }
    if known { Ok(()) } else { g.text(lang::t().map_wait, rect(34.0, 110.0, 172.0, 20.0), SMALL, Center, WHITE) }
}

fn fuel_size() -> (f32, f32) {
    (232.0, if on("fuel.table") { 160.0 } else { 78.0 })
}

fn fuel(g: &mut Gpu, hud: &Hud) -> Result<()> {
    let (t, w, (unit, k), (width, height)) = (&hud.frame, lang::t(), volume(), fuel_size());
    panel(g, rect(0.0, 0.0, width, height))?;
    let ink = if hud.fuel_laps.is_some_and(|l| l < 2.0) { BAD } else { WHITE };
    pair(g, rect(14.0, 6.0, 204.0, 30.0), w.fuel, &format!("{:.1} {unit}", t.fuel * k), Font(22, 700), ink)?;
    well(g, rect(14.0, 38.0, 204.0, 4.0), 2.0)?;
    bar(g, rect(14.0, 38.0, 204.0 * t.fuel_pct.clamp(0.0, 1.0) as f32, 4.0), 2.0, ink)?;
    let line = |g: &mut Gpu, y: f32, name: &str, cells: [&str; 2], font: Font, ink: Color| {
        g.text(name, rect(14.0, y, 92.0, 20.0), SMALL, Left, DIM)?;
        g.text(cells[0], rect(106.0, y, 58.0, 20.0), font, Right, ink)?;
        g.text(cells[1], rect(166.0, y, 52.0, 20.0), font, Right, ink)
    };
    if on("fuel.table") {
        line(g, 48.0, "", [w.per_lap[on("all.units") as usize], w.laps], SMALL, DIM)?;
        for (i, use_) in hud.usage.iter().enumerate() {
            let [a, b] = use_.filter(|u| *u > 0.0).map_or(["–".into(), "–".into()], |u| [format!("{:.2}", u * k), format!("{:.1}", t.fuel / u)]);
            line(g, 67.0 + i as f32 * 20.0, w.usage[i], [&a, &b], TEXT, WHITE)?;
        }
    }
    let (name, value, ink) = match hud.fuel_margin.map(|m| m * k) {
        None => (w.spare, "–".into(), WHITE),
        Some(m) if m >= 0.0 => (w.spare, format!("{m:.1} {unit}"), GOOD),
        Some(m) => (w.add, format!("{:.1} {unit}", -m), BAD),
    };
    pair(g, rect(14.0, height - 29.0, 204.0, 24.0), name, &value, BOLD, ink)
}

fn weather_size() -> (f32, f32) {
    (256.0, if on("weather.wind") { 112.0 } else { 89.0 })
}

fn weather(g: &mut Gpu, hud: &Hud) -> Result<()> {
    let (t, w, (width, height)) = (&hud.frame, lang::t(), weather_size());
    panel(g, rect(0.0, 0.0, width, height))?;
    let state = (1..=7).contains(&t.wetness).then(|| w.wetness[t.wetness as usize - 1]);
    g.text(state.unwrap_or("–"), rect(14.0, 4.0, 136.0, 30.0), BOLD, Left, if t.wetness > 1 { LAPPED } else { WHITE })?;
    pair(g, rect(150.0, 4.0, 92.0, 30.0), w.rain, &format!("{:.0}%", t.rain * 100.0), TEXT, WHITE)?;
    let (track, air) = ((w.track, degrees(t.track_temp)), (w.air, degrees(t.air_temp)));
    if !on("weather.wind") {
        pair(g, rect(14.0, 36.0, 228.0, 23.0), track.0, &track.1, TEXT, WHITE)?;
        return pair(g, rect(14.0, 59.0, 228.0, 23.0), air.0, &air.1, TEXT, WHITE);
    }
    // Meu carro no meio e a seta para onde o vento sopra, vista de cima com a frente do carro para cima.
    let (x, y) = (45.0, 71.0);
    g.dot(x, y, 31.0, (0, 0.45))?;
    g.fill(rect(x - 4.0, y - 9.0, 8.0, 18.0), 2.5, DIM)?;
    if t.wind > 0.3 {
        let (sin, cos) = ((t.wind_from - t.north) as f32).sin_cos();
        let to = |along: f32, side: f32| (x + along * sin + side * cos, y - along * cos + side * sin);
        let arrow = [to(13.0, 0.0), to(28.0, 7.0), to(28.0, -7.0)]; // na borda de onde vem, apontando para o carro
        g.polygon(&arrow, rect(0.0, 0.0, 0.0, 0.0), WHITE)?;
    }
    for (i, (name, value)) in [track, air, (w.wind, format!("{:.0} {}", t.wind * speed().1, speed().0))].iter().enumerate() {
        pair(g, rect(90.0, 36.0 + i as f32 * 23.0, 152.0, 23.0), name, value, TEXT, WHITE)?;
    }
    Ok(())
}

fn session_size() -> (f32, f32) {
    (256.0, 81.0 + (on("session.clock") as i32 + on("session.field") as i32) as f32 * 23.5)
}

fn session(g: &mut Gpu, hud: &Hud) -> Result<()> {
    let (t, w, limit, (width, height)) = (&hud.frame, lang::t(), hud.incident_limit, session_size());
    panel(g, rect(0.0, 0.0, width, height))?;
    let (count, ink) = incidents(hud);
    pair(g, rect(14.0, 6.0, 228.0, 30.0), w.incidents, &count, Font(22, 700), ink)?;
    well(g, rect(14.0, 38.0, 228.0, 4.0), 2.0)?;
    let part = if limit > 0 { (t.incidents as f32 / limit as f32).clamp(0.0, 1.0) } else { 0.0 };
    bar(g, rect(14.0, 38.0, 228.0 * part, 4.0), 2.0, ink)?;
    let day = format!("{:02}:{:02}", (t.day_time / 3600.0) as i32 % 24, (t.day_time / 60.0) as i32 % 60);
    let lines = [(true, hud.left.clone()), (on("session.clock"), (w.clock, day)), (on("session.field"), (w.field, thousands(hud.field.unwrap_or(0.0))))];
    for (i, (_, (name, value))) in lines.iter().filter(|l| l.0).enumerate() {
        pair(g, rect(14.0, 50.0 + i as f32 * 23.5, 228.0, 23.5), name, value, TEXT, WHITE)?;
    }
    Ok(())
}

const LINE: f32 = 25.0;
fn pit_top() -> f32 {
    if on("pit.limiter") || on("pit.box") || get("pit.near") > 0.0 { 84.0 } else { 64.0 }
}
fn pit_size() -> (f32, f32) {
    (260.0, pit_top() + if on("pit.menu") { pit::ROWS.len() as f32 * LINE + 6.0 } else { 0.0 })
}

/// Chegando ao box: quanto falta para o limite. No pit lane: velocidade contra ele, limitador e distância até a vaga.
/// Embaixo, o que será feito na parada, que se muda pelas teclas ou pelos botões escolhidos no Settings.
fn pit(g: &mut Gpu, hud: &Hud) -> Result<()> {
    let (lane, menu) = (hud.frame.on_pit || hud.preview, hud.menu());
    let head = lane || hud.near_pit().is_some();
    if !head && !menu {
        return Ok(());
    }
    let (top, (width, height)) = (if head { pit_top() } else { 6.0 }, pit_size());
    panel(g, rect(0.0, 0.0, width, if menu { top + height - pit_top() } else { top }))?;
    if head {
        pit_head(g, hud, lane)?;
    }
    if menu { pit_menu(g, hud, top) } else { Ok(()) }
}

fn pit_head(g: &mut Gpu, hud: &Hud, lane: bool) -> Result<()> {
    let (t, w, limit, (unit, k)) = (&hud.frame, lang::t(), hud.pit_limit, speed());
    let kmh = if lane && !t.on_pit { limit * 0.96 } else { t.speed * 3.6 };
    let near = hud.near_pit().filter(|_| !lane);
    let ink = match near {
        _ if limit <= 0.0 || kmh <= limit + 0.5 => GOOD,
        None => BAD,
        // Quanto é preciso frear, em m/s², para chegar à linha no limite.
        Some((m, _)) => match ((kmh / 3.6).powi(2) - (limit / 3.6).powi(2)) / (2.0 * m.max(1.0)) { 10.0.. => BAD, 5.0.. => WARN, _ => WHITE },
    };
    g.text(&format!("{:.0}", kmh / 3.6 * k), rect(16.0, 4.0, 90.0, 42.0), Font(36, 700), Left, ink)?;
    g.text(&if limit > 0.0 { format!("/ {:.0} {unit}", limit / 3.6 * k) } else { unit.into() }, rect(108.0, 10.0, 136.0, 32.0), TEXT, Right, DIM)?;
    well(g, rect(16.0, 49.0, 228.0, 4.0), 2.0)?;
    if let Some((m, sure)) = near {
        // A barra enche até a linha onde o limite começa.
        bar(g, rect(16.0, 49.0, 228.0 * (1.0 - m as f32 / get("pit.near")).clamp(0.0, 1.0), 4.0), 2.0, ink)?;
        let far = format!("{}{:.0} m", if sure { "" } else { "~" }, m);
        return pair(g, rect(16.0, 58.0, 228.0, 22.0), w.entry, &far, BOLD, WHITE);
    }
    if limit > 0.0 {
        bar(g, rect(16.0, 49.0, 228.0 * (kmh / limit / 1.25).clamp(0.0, 1.0) as f32, 4.0), 2.0, ink)?;
        g.fill(rect(16.0 + 228.0 / 1.25 - 1.0, 46.0, 2.0, 10.0), 0.0, WHITE)?;
    }
    let limiter = t.warnings & 0x10 != 0;
    let ahead = if t.on_pit { hud.box_m } else { 120.0 };
    let used = if on("pit.box") && (0.0..1000.0).contains(&ahead) { g.write(&format!("{} {ahead:.0} m", w.your_box), rect(120.0, 59.0, 124.0, 20.0), SMALL, Right, WHITE)? } else { 0.0 };
    if !on("pit.limiter") || t.replay { // em replay não se sabe se ele está ligado
        return Ok(());
    }
    g.text(w.limiter[limiter as usize], rect(16.0, 59.0, 222.0 - used, 20.0), SMALL, Left, if limiter { GOOD } else { DIM })
}

fn pit_menu(g: &mut Gpu, hud: &Hud, top: f32) -> Result<()> {
    let (s, w, (unit, k)) = (&hud.frame.stop, lang::t(), volume());
    for (i, flag) in pit::ROWS.into_iter().enumerate() {
        let (r, picked, marked) = (rect(8.0, top + i as f32 * LINE, 244.0, LINE), i == hud.row, s.flags & flag != 0);
        if picked {
            raised(g, rect(r.x - 3.0, r.y + 0.5, r.w + 6.0, r.h - 1.0), 4.0)?;
        }
        let name = [w.blocks[8], w.tires, w.visor, w.fast][i]; // o oitavo bloco é o do combustível, por extenso
        let value = rect(r.x + 122.0, r.y, 114.0, r.h);
        g.text(name, rect(r.x + 8.0, r.y, if flag == pit::FAST { 150.0 } else { 170.0 }, r.h), if picked { BOLD } else { TEXT }, Left, if picked { WHITE } else { SOFT })?;
        match flag {
            pit::FUEL if marked => g.text(&format!("+{} {unit}", short(s.fuel * k)), value, BOLD, Right, WHITE)?,
            pit::FUEL => g.text("–", value, TEXT, Right, DIM)?,
            // As quatro rodas vistas de cima; acesas, as que serão trocadas.
            pit::TIRES => for n in 0..4 {
                let wheel = rect(value.x + value.w - 22.0 + (n % 2) as f32 * 13.0, r.y + 3.5 + (n / 2) as f32 * 10.0, 7.0, 8.0);
                g.fill(wheel, 2.0, if s.flags >> n & 1 != 0 { WHITE } else { (0xffffff, 0.2) })?;
            },
            _ => switch(g, value, marked)?,
        }
        if flag == pit::FAST && s.fast < 255 {
            g.text(&format!("{}x", s.fast), rect(value.x, r.y, value.w - 40.0, r.h), SMALL, Right, DIM)?;
        }
    }
    Ok(())
}

// ---------- danos ----------
// Um GT3 de motor central visto de cima, com a frente para cima; desenho próprio, inspirado na Ferrari 296.
// De cada contorno está só a metade direita, da frente para trás: a esquerda é o espelho.
type Half = &'static [(f64, f64)];
const SPLITTER: Half = &[(0.0, -72.5), (11.0, -71.5), (21.0, -67.5), (28.0, -60.5), (31.8, -51.0), (31.8, -42.0), (20.0, -38.0), (0.0, -38.0)];
const BODY: Half = &[
    (0.0, -70.0), (10.0, -69.0), (19.0, -65.2), (25.5, -58.5), (29.5, -50.0), (31.0, -41.0), (30.6, -32.0), (28.6, -23.0), (27.4, -13.0), (27.2, -3.0),
    (28.0, 7.0), (30.2, 15.0), (32.0, 24.0), (32.4, 35.0), (32.0, 46.0), (30.0, 55.0), (26.5, 60.5), (16.0, 62.0), (0.0, 62.5),
];
const HOOD: Half = &[(0.0, -65.0), (8.5, -64.2), (13.0, -61.5), (15.0, -53.0), (17.6, -42.0), (18.6, -34.5), (16.0, -35.0), (9.0, -40.0), (0.0, -41.5)];
const DUCT: Half = &[(0.0, -58.5), (6.5, -58.0), (8.2, -55.5), (9.6, -50.0), (8.0, -48.2), (0.0, -48.0)];
const GLASS: Half = &[(0.0, -40.5), (9.0, -39.0), (16.0, -34.0), (20.4, -26.0), (22.4, -15.0), (22.4, -3.0), (20.8, 8.0), (17.5, 16.5), (11.0, 20.0), (0.0, 21.0)];
const ROOF: Half = &[(0.0, -14.0), (9.0, -13.2), (14.2, -10.5), (16.4, -4.0), (16.4, 5.0), (16.4, 13.0), (17.4, 20.0), (13.0, 24.0), (0.0, 24.5)];
const TAIL: Half = &[(0.0, 26.0), (9.0, 25.6), (14.5, 26.5), (17.2, 33.0), (18.6, 43.0), (17.8, 52.0), (13.0, 55.8), (0.0, 56.5)];
const ENGINE: Half = &[(0.0, 29.5), (6.0, 29.8), (8.4, 32.0), (7.6, 39.0), (4.5, 46.5), (0.0, 47.5)];
const LAMP: [(f32, f32); 5] = [(19.8, -62.2), (24.6, -57.6), (27.8, -50.0), (25.4, -51.8), (21.2, -58.2)];
const MIRROR: [(f32, f32); 4] = [(30.0, -37.5), (37.4, -37.0), (38.4, -32.6), (31.0, -32.2)];
/// Riscos de um lado: junções da lataria e frisos de ventilação.
const SEAMS: [((f32, f32), (f32, f32)); 5] = [((12.5, -68.0), (12.5, -62.0)), ((19.2, -29.0), (30.0, -29.0)), ((21.0, 6.0), (27.8, 6.0)), ((15.5, 18.0), (31.0, 18.0)), ((12.5, 56.0), (12.5, 62.0))];
const VENTS: [((f32, f32), (f32, f32)); 7] = [
    ((21.6, -46.5), (27.4, -45.5)), ((22.0, -43.0), (28.0, -42.0)), ((22.2, -39.5), (28.2, -38.5)),
    ((11.4, 34.0), (15.0, 33.0)), ((11.4, 38.0), (15.8, 37.0)), ((11.2, 42.0), (16.2, 41.0)), ((24.6, 9.5), (29.0, 16.5)),
];

fn damage(g: &mut Gpu, hud: &Hud) -> Result<()> {
    let (t, w) = (&hud.frame, lang::t());
    let sample = [2.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, HEAVY, 0.0];
    let (needed, zones) = if hud.preview { (OPTIONAL, &sample) } else { (t.warnings & (REQUIRED | OPTIONAL), &hud.damage.zones) };
    if needed == 0 && zones.iter().all(|z| *z == 0.0) && !on("damage.intact") {
        return Ok(());
    }
    panel(g, rect(0.0, 0.0, 150.0, 186.0))?;
    car(g, (75.0, 85.0), |zone| {
        // Amarelo é batida leve, vermelho é forte. Meio cinza enquanto o jogo não diz que há o que reparar.
        let c = heat((zones[zone] / HEAVY).clamp(0.1, 1.0) as f32).0;
        let gray = [16, 8, 0].iter().fold(0, |out, shift| out | ((((c >> shift) & 255) + 0x76) / 2) << shift);
        (zones[zone] > 0.0).then_some((if needed != 0 { c } else { gray }, 1.0))
    })?;
    if t.replay {
        return Ok(()); // o jogo não diz se precisa de reparo
    }
    let (level, ink) = match needed { 0 => (0, DIM), n if n & REQUIRED != 0 => (2, BAD), _ => (1, WARN) };
    let text = if t.repair > 0.0 { clock(t.repair.ceil()) } else { w.repairs[level].into() };
    g.text(&text, rect(6.0, 161.0, 138.0, 22.0), if t.repair > 0.0 { BOLD } else { SMALL }, Center, ink)
}

/// O carro, com as partes de Damage::zones pintadas da cor que tint der.
fn car(g: &mut Gpu, (cx, cy): (f32, f32), tint: impl Fn(usize) -> Option<Color>) -> Result<()> {
    const PAINT: (Color, Color) = ((0x93989e, 1.0), (0x5f6368, 1.0));
    const DARK: Color = (0x0b0c0d, 1.0);
    let at = |(x, y): (f32, f32), side: f32| (cx + x * side, cy + y);
    let part = |x: f32, y: f32, w: f32, h: f32| rect(cx + x, cy + y, w, h);
    let all = part(-35.0, -70.0, 70.0, 135.0);
    let curve = |half: Half| -> Vec<(f32, f32)> {
        let left = half.iter().rev().filter(|p| p.0 > 0.0).map(|p| (-p.0, p.1));
        smooth(&smooth(&half.iter().copied().chain(left).collect::<Vec<_>>())).iter().map(|p| at((p.0 as f32, p.1 as f32), 1.0)).collect()
    };
    let (body, hood, tail) = (curve(BODY), curve(HOOD), curve(TAIL));
    g.polygon(&curve(SPLITTER), all, DARK)?;
    g.fill(part(-25.0, 56.0, 50.0, 9.0), 2.0, DARK)?;
    for side in [-1.0, 1.0] {
        for (x, y, w, h) in [(29.6, -41.0, 8.0, 24.0), (31.0, 36.0, 9.0, 27.0)] {
            g.fill(part(x * side - w / 2.0, y - h / 2.0, w, h), 2.5, (0x050506, 1.0))?;
        }
        g.line(at((20.0, -29.0), side), at((31.0, -34.0), side), 1.6, DARK)?;
        g.polygon(&MIRROR.map(|p| at(p, side)), all, (0x84898f, 1.0))?;
    }
    g.polygon(&body, all, PAINT)?;
    for (first, y, h) in [(0, -72.0, 43.0), (3, -29.0, 47.0), (6, 18.0, 46.0)] {
        for (zone, x) in [(first, -36.0), (first + 2, 12.5)] {
            if let Some(c) = tint(zone) {
                g.clip(part(x, y, 23.5, h), |g| g.polygon(&body, all, c))?;
            }
        }
    }
    // O capô e a tampa do motor levam junto o meio do para-choque.
    for (zone, lid, y) in [(1, &hood, -72.0), (7, &tail, 54.0)] {
        let paint = tint(zone).map_or(PAINT, |c| (c, c));
        g.clip(part(-12.5, y, 25.0, 12.0), |g| g.polygon(&body, all, paint))?;
        g.polygon(lid, all, paint)?;
        g.lines(lid, true, &[(1.0, (0x0e0f10, 0.75))])?;
    }
    for side in [-1.0, 1.0] {
        for (lines, width, c) in [(&SEAMS[..], 1.0, (0x0e0f10, 0.75)), (&VENTS[..], 1.5, (0x0b0c0d, 0.8))] {
            for (a, b) in lines {
                g.line(at(*a, side), at(*b, side), width, c)?;
            }
        }
        g.polygon(&LAMP.map(|p| at(p, side)), all, (0xf5f6f6, 0.9))?;
    }
    g.lines(&body, true, &[(4.0, (0, 0.18)), (1.0, (0xffffff, 0.3))])?; // a lataria cai para os lados, e a luz pega na borda
    for hole in [DUCT, ENGINE] {
        let hole = curve(hole);
        g.polygon(&hole, all, DARK)?;
        g.lines(&hole, true, &[(0.8, (0xffffff, 0.22))])?;
    }
    g.polygon(&curve(GLASS), part(0.0, -40.0, 0.0, 60.0), ((0x2a2f34, 1.0), (0x0c0d0f, 1.0)))?;
    for side in [-1.0, 1.0] {
        for (a, b) in [((13.4, -11.0), (18.4, -28.0)), ((16.4, 1.0), (22.0, 1.5))] {
            g.line(at(a, side), at(b, side), 1.8, (0x7b8086, 1.0))?; // colunas
        }
    }
    g.polygon(&curve(ROOF), part(0.0, -14.0, 0.0, 38.0), ((0x9ea3a9, 1.0), (0x767b81, 1.0)))?;
    for side in [-1.0, 1.0] {
        g.line(at((9.0, 53.0), side), at((9.0, 65.0), side), 2.2, DARK)?; // apoios da asa
        g.fill(part(30.6 * side - 1.2, 59.5, 2.4, 13.0), 1.0, (0x8d9298, 1.0))?;
    }
    g.fill(part(-30.0, 63.0, 60.0, 7.5), 1.0, ((0x7b8086, 1.0), (0x3f4347, 1.0)))?; // asa
    g.fill(part(-30.0, 68.6, 60.0, 1.2), 0.5, (0x0b0c0d, 0.7))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{demo, layout::Layout, options};
    use windows::{Win32::UI::WindowsAndMessaging::*, core::w};

    #[test]
    fn aviso_do_radar_vai_do_amarelo_ao_vermelho() {
        let at = |d: f64| heat(nearness(d, 12.0) as f32);
        let green = |d: f64| at(d).0 >> 8 & 0xff; // quanto menos verde, mais vermelho
        assert_eq!(at(12.0).1, 0.0, "na beira do alcance ainda não há nada");
        assert!(at(11.0).1 >= FIRST && green(11.0) > 180, "aparece já amarelo e visível: {:x?}", at(11.0));
        assert!([11.0, 9.5, 8.0, 6.5, 5.0].windows(2).all(|d| green(d[0]) > green(d[1]) && at(d[0]).1 < at(d[1]).1), "mais vermelho e mais forte quanto mais perto");
        assert_eq!(at(4.6), (0xf02318, 1.0), "colado");
    }

    // Desenha tudo de verdade, em todas as línguas: nada pode falhar nem sair cortado.
    #[test]
    fn todo_texto_cabe_em_todas_as_linguas() {
        let hwnd = unsafe { CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP, w!("STATIC"), w!(""), WS_POPUP, 0, 0, 400, 400, None, None, None, None).unwrap() };
        let mut gpu = Gpu::new(hwnd, 400, 400).unwrap();
        let s = demo::session();
        let base = demo::frame(demo::START);
        let layout = Layout::load("nao-existe".into());
        let mut round = 0;
        // os casos com os textos mais largos: chuva, incidentes, faltando combustível, box, tempo no lugar de voltas
        let wide = Frame { incidents: 14, rain: 1.0, fuel: 102.4, track_temp: -12.0, wind: 30.0, on_pit: true, time_remain: 86399.0, laps_total: 32767, rpm: 12950.0, speed: 95.0, ..base.clone() };
        let kinds = ["Race", "Practice", "Warmup", "Offline Testing", "Open Qualify", "Race", "Race"].into_iter().zip(1..);
        let mut huds: Vec<_> = kinds.map(|(kind, wetness)| {
            let mut s = s.clone();
            s.types.insert(0, kind.into());
            s.fixed_setup = wetness % 2 == 0;
            (Hud::demo(&s), s, wetness)
        }).collect();
        let shape = huds[0].0.map.shape.clone();
        let mut cut = vec![];
        for i in 0..lang::LANGS.len() {
            lang::set(i);
            for (hud, s, wetness) in &mut huds {
                for (n, bits) in [0x10000, 0x100000, 0x10, 0x1, 0x8, 0x20, 0x2, 0x4].into_iter().enumerate() {
                    let f = if n % 2 == 0 { base.clone() } else { wide.clone() };
                    (0..15).for_each(|_| hud.update(Frame { flags: bits, wetness: *wetness, ..f.clone() }, s));
                    if n % 3 == 2 {
                        hud.delta = None;
                    }
                    hud.fuel_margin = Some(if n < 4 { -101.5 } else { 101.5 });
                    hud.map.shape = if n == 3 { vec![] } else { shape.clone() };
                    let mut result = Ok(());
                    (gpu.side, gpu.no_fuel) = ([-1.0, 0.0, 1.0][round % 3], round % 5 == 0);
                    gpu.frame(false, |g| result = BLOCKS.iter().try_for_each(|b| (b.still)(g, hud).and_then(|_| (b.live)(g, hud))).and_then(|_| crate::paint_editor(g, (400.0, 400.0), (0.0, 0.0), round % (BLOCKS.len() + 2), &layout, (round % 4 > 0).then_some(&*s), (round % 3 == 0).then_some(round % 4)))).unwrap();
                    result.unwrap();
                    // da próxima vez, outra página do Settings e outro valor em cada opção
                    round += 1;
                    for (k, o) in options::OPTS.iter().enumerate() {
                        for b in BLOCKS.iter().filter(|b| options::list(b.id).any(|x| std::ptr::eq(x, o)) || o.id.starts_with("all.")) {
                            let values = o.values();
                            options::set(&o.of(b.id), values[(round / 14 + round + k) % values.len()]);
                        }
                    }
                }
            }
            // O Windows do GitHub pode não ter as letras de fora do alfabeto latino, e aí a largura não vale nada.
            let ours = lang::t().name.is_ascii() || matches!(lang::t().code, "es" | "fr" | "pt");
            cut.extend(gpu.cut.drain(..).filter(|_| ours || std::env::var_os("CI").is_none()).map(|c| format!("{}: {c}", lang::t().code)));
        }
        lang::set(0);
        cut.sort();
        cut.dedup();
        assert!(cut.is_empty(), "não coube: {cut:#?}");
    }
}
