//! Os blocos do HUD: tamanho, lugar padrão e desenho de cada um. Medidas em pixels, com o bloco começando em (0, 0).
use crate::{
    gpu::{Align::*, Color, Font, Gpu, Rect, rect},
    hud::{Hud, TRACE, lap_time, signed},
    logic::{CAR_M, RADAR_M, Row},
};
use windows::core::Result;

pub struct Block {
    pub id: &'static str,
    pub name: &'static str,
    pub w: f32,
    pub h: f32,
    pub draw: fn(&mut Gpu, &Hud) -> Result<()>,
}

pub const BLOCKS: [Block; 7] = [
    Block { id: "radar", name: "Radar", w: 150.0, h: 300.0, draw: radar },
    Block { id: "standings", name: "Classificação", w: 368.0, h: 254.0, draw: standings },
    Block { id: "delta", name: "Delta", w: 260.0, h: 84.0, draw: delta },
    Block { id: "times", name: "Tempos", w: 280.0, h: 129.0, draw: times },
    Block { id: "relative", name: "Relative", w: 340.0, h: 218.0, draw: relative },
    Block { id: "pedals", name: "Pedais", w: 234.0, h: 112.0, draw: pedals },
    Block { id: "cluster", name: "Painel", w: 388.0, h: 152.0, draw: cluster },
];

const GAP: f32 = 24.0;
pub fn default_place(i: usize, w: f32, h: f32) -> (f32, f32) {
    let b = &BLOCKS[i];
    let (center, right, bottom) = ((w - b.w) / 2.0, w - b.w - GAP, h - b.h - GAP);
    match b.id {
        "radar" => (center, h * 0.18),
        "delta" => (center, h * 0.08),
        "times" => (right, GAP),
        "relative" => (GAP, bottom),
        "pedals" => (w - 388.0 - b.w - GAP * 2.0, bottom),
        "cluster" => (right, bottom),
        _ => (GAP, GAP),
    }
}

pub const TEXT: Font = Font(15, 500);
pub const BOLD: Font = Font(15, 700);
pub const SMALL: Font = Font(13, 500);
pub const WHITE: Color = (0xffffff, 1.0);
pub const GOOD: Color = (0x00ff85, 1.0);
const BAD: Color = (0xff5a4d, 1.0);
const WARN: Color = (0xffcc31, 1.0);
const DIM: Color = (0xc4c4c4, 1.0);
const PANEL: Color = (0x000000, 0.7);
const DARK: Color = (0x4c4c4c, 1.0);

fn good_if(ok: bool) -> Color {
    if ok { GOOD } else { BAD }
}

// ---------- radar ----------
/// Só o que é certo: carro com lado confirmado pelo spotter aparece como carro; sem lado, como um traço na distância dele.
fn radar(g: &mut Gpu, hud: &Hud) -> Result<()> {
    const PX: f32 = 7.0; // pixels por metro
    const LANE: f32 = 26.0;
    const CAR: Rect = rect(-7.0, -17.5, 14.0, 35.0);
    const EDGE: Color = (0x000000, 0.55);
    let r = &hud.radar;
    if r.left + r.right + r.cars.len() == 0 {
        return Ok(());
    }
    let (cx, cy) = (75.0, 150.0);
    if r.left > 0 {
        g.glow(rect(cx - 7.0 - 64.0, cy - 64.0, 64.0, 128.0), (cx - 7.0, cy), 64.0, (0xff1414, 0.95))?;
    }
    if r.right > 0 {
        g.glow(rect(cx + 7.0, cy - 64.0, 64.0, 128.0), (cx + 7.0, cy), 64.0, (0xff1414, 0.95))?;
    }
    for c in &r.cars {
        let d = c.d as f32;
        let alpha = ((RADAR_M as f32 - d.abs()) / 8.0).clamp(0.0, 1.0); // entra e sai aos poucos
        if c.lane == 0 {
            // o para-choque dele que está virado para mim
            let y = cy - d.signum() * (d.abs() - CAR_M as f32 / 2.0) * PX;
            g.fill(rect(cx - 24.0, y - 3.0, 48.0, 6.0), 3.0, (0, 0.55 * alpha));
            g.fill(rect(cx - 23.0, y - 2.0, 46.0, 4.0), 2.0, (0xffffff, alpha));
        } else {
            let car = rect(cx + c.lane as f32 * LANE + CAR.x, cy - d * PX + CAR.y, CAR.w, CAR.h);
            g.fill(car, 3.0, (0xffffff, alpha));
            g.outline(car, 3.0, 1.0, false, (0, EDGE.1 * alpha));
        }
    }
    let me = rect(cx + CAR.x, cy + CAR.y, CAR.w, CAR.h);
    g.fill(me, 3.0, (0x2fd10a, 1.0));
    g.outline(me, 3.0, 1.0, false, EDGE);
    Ok(())
}

// ---------- tabelas ----------
const ROW: f32 = 27.5;
const HEAD: f32 = 25.0;

type Cell = (String, Color);

/// Larguras das colunas; a segunda é o nome, alinhada à esquerda.
fn table(g: &mut Gpu, y: f32, widths: &[f32], head: &[&str], rows: Vec<(bool, Vec<Cell>)>) -> Result<()> {
    let line = |g: &mut Gpu, y: f32, h: f32, cells: &[Cell], strong: bool, small: bool| -> Result<()> {
        let mut x = 0.0;
        for (i, ((text, color), w)) in cells.iter().zip(widths).enumerate() {
            let font = if small { SMALL } else if strong || i == 0 { BOLD } else { TEXT };
            g.text(text, rect(x + 6.0, y, w - 12.0, h), font, if i == 1 { Left } else { Right }, *color)?;
            x += w;
        }
        Ok(())
    };
    line(g, y, HEAD, &head.iter().map(|h| (h.to_string(), DIM)).collect::<Vec<_>>(), false, true)?;
    for (i, (me, cells)) in rows.iter().enumerate() {
        let top = y + HEAD + i as f32 * ROW;
        if *me {
            g.fill(rect(0.0, top, widths.iter().sum(), ROW), 0.0, (WARN.0, 0.22));
        }
        line(g, top, ROW, cells, *me, false)?;
    }
    Ok(())
}

fn position(r: &Row) -> String {
    if r.pos > 0 { r.pos.to_string() } else { "–".into() }
}

fn standings(g: &mut Gpu, hud: &Hud) -> Result<()> {
    let rows = hud.standings.iter().map(|r| {
        let ink = if r.pit { (0x9a9a9a, 1.0) } else { WHITE };
        let gap = match r.gap {
            _ if r.me => "–".into(),
            _ if r.laps != 0 => format!("{} V", signed(r.laps as f64, 0)),
            Some(gap) => signed(gap, 1),
            None => "–".into(),
        };
        let gain = match r.gain {
            Some(n) if n != 0 => (signed(n as f64, 0), good_if(n > 0)),
            n => (n.map_or("–", |_| "0").into(), ink),
        };
        (r.me, vec![(position(r), ink), (r.name.clone(), ink), gain, (gap, ink), (lap_time(r.time), ink)])
    });
    let rows: Vec<_> = rows.collect();
    g.fill(rect(0.0, 0.0, 368.0, 36.0 + HEAD + rows.len() as f32 * ROW), 10.0, PANEL);
    g.shape(rect(0.0, 0.0, 368.0, 36.0), [10.0, 10.0, 0.0, 0.0], (0, 0.45))?;
    g.text(&hud.title, rect(10.0, 0.0, 130.0, 36.0), BOLD, Left, WHITE)?;
    g.text(&hud.progress, rect(130.0, 0.0, 108.0, 36.0), TEXT, Center, WHITE)?;
    if let Some(f) = hud.flag {
        g.fill(rect(244.0, 7.0, 114.0, 22.0), 4.0, (f.bg, 1.0));
        g.text(f.text, rect(244.0, 7.0, 114.0, 22.0), BOLD, Center, (f.fg, 1.0))?;
    }
    let last = if hud.race { "Última" } else { "Melhor" };
    table(g, 36.0, &[36.0, 138.0, 42.0, 62.0, 90.0], &["", "Piloto", "Pos", "Int", last], rows)
}

fn relative(g: &mut Gpu, hud: &Hud) -> Result<()> {
    let rows = hud.relative.iter().map(|r| {
        let ink = match r.laps {
            _ if r.me => WHITE,
            _ if r.pit => (0x9a9a9a, 1.0),
            ..0 => (0x6cc4ff, 1.0),
            1.. => (0xff7d6e, 1.0),
            0 => WHITE,
        };
        let ir = match r.ir { ..=0 => "–".into(), 1..1000 => r.ir.to_string(), _ => format!("{:.1}k", r.ir as f64 / 1000.0) };
        let gap = if r.pit { "box".into() } else { signed(r.gap.unwrap_or(0.0), 1) };
        (r.me, vec![(position(r), ink), (r.name.clone(), ink), (ir, ink), (gap, ink)])
    });
    let rows: Vec<_> = rows.collect();
    g.fill(rect(0.0, 0.0, 340.0, HEAD + rows.len() as f32 * ROW), 10.0, PANEL);
    table(g, 0.0, &[36.0, 190.0, 52.0, 62.0], &["", "Relative", "iR", "Gap"], rows)
}

// ---------- delta e tempos ----------
fn delta(g: &mut Gpu, hud: &Hud) -> Result<()> {
    g.fill(rect(0.0, 0.0, 260.0, 84.0), 10.0, PANEL);
    let (text, ink) = hud.delta.map_or(("–".into(), WHITE), |d| (signed(d, 2), good_if(d <= 0.0)));
    g.text(&text, rect(14.0, 6.0, 232.0, 34.0), Font(30, 700), Center, ink)?;
    g.fill(rect(14.0, 45.0, 232.0, 8.0), 4.0, (0x3a3a3a, 1.0));
    if let Some(d) = hud.delta {
        let w = (d.abs() as f32).min(1.0) * 116.0; // barra cheia = 1 s
        g.fill(rect(if d < 0.0 { 130.0 - w } else { 130.0 }, 45.0, w, 8.0), 4.0_f32.min(w / 2.0), ink);
    }
    g.fill(rect(129.0, 45.0, 2.0, 8.0), 0.0, WHITE);
    g.text(hud.delta_label, rect(4.0, 58.0, 252.0, 18.0), SMALL, Center, DIM)
}

fn times(g: &mut Gpu, hud: &Hud) -> Result<()> {
    g.fill(rect(0.0, 0.0, 280.0, 129.0), 10.0, PANEL);
    let t = &hud.frame;
    for (y, h, label, value, font, ink) in [
        (8.0, 32.0, "Atual", t.current, Font(23, 700), WHITE),
        (40.0, 24.0, "Última", t.last, TEXT, WHITE),
        (64.0, 24.0, "Melhor", t.best, BOLD, GOOD),
    ] {
        g.text(label, rect(12.0, y, 80.0, h), TEXT, Left, DIM)?;
        g.text(&lap_time(value), rect(92.0, y, 176.0, h), font, Right, ink)?;
    }
    let n = hud.sector_count;
    let w = (256.0 - 5.0 * (n.max(1) - 1) as f32) / n.max(1) as f32;
    for i in 0..n {
        let x = 12.0 + i as f32 * (w + 5.0);
        let done = hud.sectors.last.get(&i).filter(|_| i != hud.sectors.idx);
        let (ink, text) = match done {
            None if i == hud.sectors.idx => (WARN, format!("S{}", i + 1)),
            None => ((0x6b6b6b, 1.0), format!("S{}", i + 1)),
            Some(s) => (good_if(s.diff.is_none_or(|d| d <= 0.0)), s.diff.map_or(format!("{:.1}", s.time), |d| signed(d, 2))),
        };
        g.fill(rect(x, 94.0, w, 4.0), 0.0, ink);
        g.text(&text, rect(x, 101.0, w, 18.0), SMALL, Center, WHITE)?;
    }
    Ok(())
}

// ---------- pedais e painel ----------
fn pedals(g: &mut Gpu, hud: &Hud) -> Result<()> {
    g.fill(rect(0.0, 0.0, 234.0, 112.0), 10.0, PANEL);
    let line = |pick: fn(&(f32, f32)) -> f32| -> Vec<(f32, f32)> {
        let from = (TRACE - hud.trace.len()) as f32;
        hud.trace.iter().enumerate().map(|(i, p)| (10.0 + from + i as f32, 100.0 - pick(p) * 88.0)).collect()
    };
    g.polyline(&line(|p| p.0), 2.5, GOOD)?;
    g.polyline(&line(|p| p.1), 2.5, BAD)?;
    for (x, value, ink) in [(188.0, hud.frame.brake, BAD), (210.0, hud.frame.throttle, GOOD)] {
        let h = 92.0 * value.clamp(0.0, 1.0) as f32;
        g.fill(rect(x, 10.0, 14.0, 92.0), 3.0, (0x333333, 1.0));
        g.fill(rect(x, 102.0 - h, 14.0, h), 3.0_f32.min(h / 2.0), ink);
    }
    Ok(())
}

fn cluster(g: &mut Gpu, hud: &Hud) -> Result<()> {
    let (t, Some(shift)) = (&hud.frame, hud.shift) else { return Ok(()) };
    let rev = match shift.lights { 12.. => (0xff3b30, 1.0), 8.. => WARN, _ => GOOD };
    // Fundo vermelho parado e só as luzes piscando: área grande de vermelho piscando rápido é risco para quem tem fotossensibilidade.
    g.shape(rect(0.0, 0.0, 388.0, 120.0), [60.0, 18.0, 0.0, 60.0], if shift.flash { (0xce1010, 0.92) } else { PANEL })?;
    g.ring((60.0, 60.0), 45.0, 1.0, 8.0, DARK)?;
    g.ring((60.0, 60.0), 45.0, shift.pct as f32, 8.0, if shift.flash { WHITE } else { rev })?;
    let gear = match t.gear { ..0 => "R".into(), 0 => "N".into(), n => n.to_string() };
    g.text(&gear, rect(8.0, 8.0, 104.0, 104.0), Font(46, 800), Center, WHITE)?;
    let blink = shift.flash && (t.time * 7.0) as i64 % 2 == 0;
    for i in 0..12 {
        let ink = match i < shift.lights {
            false => DARK,
            true if shift.flash => (0xffffff, if blink { 0.25 } else { 1.0 }),
            true => rev,
        };
        g.dot(136.5 + i as f32 * 20.27, 30.0, 6.5, ink);
    }
    let label = if shift.flash { WHITE } else { DIM };
    for (x, name, value) in [(130.0, "km/h", t.speed * 3.6), (246.0, "rpm", t.rpm)] {
        g.text(name, rect(x, 45.0, 110.0, 20.0), TEXT, Left, label)?;
        g.text(&format!("{value:.0}"), rect(x, 64.0, 120.0, 32.0), Font(29, 700), Left, WHITE)?;
    }

    let foot = rect(58.0, 120.0, 330.0, 32.0);
    let low = hud.fuel_laps.is_some_and(|l| l < 2.0);
    g.shape(foot, [0.0, 0.0, 16.0, 16.0], (0, 0.85))?;
    let or_dash = |v: Option<f64>, f: fn(f64) -> String| v.map_or("–".into(), f);
    for (x, w, name, value, ink) in [
        (72.0, 104.0, "Comb.", format!("{:.1} L", t.fuel), if low { BAD } else { WHITE }),
        (188.0, 82.0, "Voltas", or_dash(hud.fuel_laps, |v| format!("{v:.1}")), if low { BAD } else { WHITE }),
        (282.0, 94.0, "Fim", or_dash(hud.fuel_margin, |v| format!("{} L", signed(v, 1))), hud.fuel_margin.map_or(WHITE, |m| good_if(m >= 0.0))),
    ] {
        g.text(name, rect(x, 120.0, w, 32.0), SMALL, Left, DIM)?;
        g.text(&value, rect(x, 120.0, w, 32.0), BOLD, Right, ink)?;
    }
    Ok(())
}
