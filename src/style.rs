//! O material do HUD: vidro escuro que flutua sobre o jogo, rebaixos para as medidas e uma única coisa em relevo, você.
//! Cor só quando quer dizer algo: verde ganhou, vermelho perdeu, amarelo é atenção. O resto é branco e cinza.
use crate::gpu::{Align, Color, Font, Gpu, Rect, rect};
use windows::core::Result;

pub const TEXT: Font = Font(15, 500);
pub const BOLD: Font = Font(15, 700);
pub const SMALL: Font = Font(13, 500);
pub const WHITE: Color = (0xf5f6f6, 1.0);
pub const SOFT: Color = (0xd3d5d8, 1.0); // os outros pilotos
pub const DIM: Color = (0x9b9ea3, 1.0);  // nomes dos valores
pub const FAINT: Color = (0x6f7276, 1.0); // quem está no box
pub const GOOD: Color = (0x45cf82, 1.0);
pub const BAD: Color = (0xf4594c, 1.0);
pub const WARN: Color = (0xf6b93b, 1.0);
pub const FASTEST: Color = (0xc183ff, 1.0); // quem acabou de fazer a volta mais rápida
pub const INK: Color = (0x121314, 1.0); // letra sobre fundo claro
pub const FACE: (Color, Color) = ((0x232528, 1.0), (0x121314, 1.0)); // a transparência vem de Gpu::glass
pub const RADIUS: f32 = 6.0;

fn grow(r: Rect, by: f32) -> Rect {
    rect(r.x - by, r.y - by, r.w + by * 2.0, r.h + by * 2.0)
}

pub fn panel(g: &mut Gpu, r: Rect) -> Result<()> {
    plate(g, r, [RADIUS; 4], FACE)
}

pub fn pill(g: &mut Gpu, r: Rect) -> Result<()> {
    plate(g, r, [r.h / 2.0; 4], FACE)
}

/// O mesmo material com um raio em cada canto e outra cor.
pub fn plate(g: &mut Gpu, r: Rect, corners: [f32; 4], (top, bottom): (Color, Color)) -> Result<()> {
    let glass = g.glass;
    if glass == 0.0 {
        return Ok(());
    }
    for i in 0..5 {
        let by = i as f32 * 2.0;
        let s = grow(r, by);
        g.shape(rect(s.x, s.y + 4.0, s.w, s.h), corners.map(|c| c + by), (0, 0.065 * glass))?;
    }
    g.shape(r, corners, ((top.0, top.1 * glass), (bottom.0, bottom.1 * glass)))?;
    g.shape_outline(grow(r, -0.5), corners.map(|c| c - 0.5), 1.0, ((0xffffff, 0.27 * glass), (0xffffff, 0.045 * glass)))
}

/// Peça um degrau acima do painel.
pub fn raised(g: &mut Gpu, r: Rect, radius: f32) -> Result<()> {
    g.fill(rect(r.x, r.y + 1.5, r.w, r.h), radius, (0, 0.4))?;
    g.fill(r, radius, ((0x47494d, 0.97), (0x36383b, 0.97)))?;
    g.fill(rect(r.x + radius, r.y, r.w - radius * 2.0, 1.0), 0.0, (0xffffff, 0.16))
}

/// Rebaixo onde corre uma barra ou um gráfico.
pub fn well(g: &mut Gpu, r: Rect, radius: f32) -> Result<()> {
    g.fill(r, radius, (0, 0.45))?;
    g.fill(rect(r.x + radius, r.y + r.h, r.w - radius * 2.0, 1.0), 0.0, (0xffffff, 0.07))
}

/// Barra dentro de um rebaixo.
pub fn bar(g: &mut Gpu, r: Rect, radius: f32, c: Color) -> Result<()> {
    if r.w < 0.5 || r.h < 0.5 {
        return Ok(());
    }
    g.fill(r, radius.min(r.w / 2.0).min(r.h / 2.0), c)
}

/// A plaquinha branca com a minha posição, igual nas tabelas e no mapa.
pub fn tag(g: &mut Gpu, r: Rect, radius: f32, text: &str) -> Result<()> {
    g.fill(r, radius, WHITE)?;
    g.text(text, r, BOLD, Align::Center, INK)
}

pub fn key(g: &mut Gpu, r: Rect, text: &str, on: bool) -> Result<()> {
    if on {
        g.fill(r, 4.0, WHITE)?;
    } else {
        raised(g, r, 4.0)?;
    }
    g.text(text, rect(r.x + 6.0, r.y, r.w - 12.0, r.h), if on { BOLD } else { TEXT }, Align::Center, if on { INK } else { WHITE })
}

/// Chave de ligar e desligar, encostada à direita de r.
pub fn switch(g: &mut Gpu, r: Rect, on: bool) -> Result<()> {
    let track = rect(r.x + r.w - 32.0, r.y + r.h / 2.0 - 8.5, 32.0, 17.0);
    g.fill(track, 8.5, if on { WHITE } else { (0, 0.45) })?;
    if !on {
        g.outline(grow(track, -0.5), 8.0, 1.0, false, (0xffffff, 0.28))?;
    }
    g.dot(track.x + if on { 23.5 } else { 8.5 }, track.y + 8.5, 5.5, if on { INK } else { DIM })
}

/// Valor entre duas setas, encostado à direita de r. more diz se ainda dá para diminuir e aumentar.
pub const STEPPER: f32 = 176.0;
pub fn stepper(g: &mut Gpu, r: Rect, value: &str, more: [bool; 2]) -> Result<()> {
    let r = rect(r.x + r.w - STEPPER, r.y + 1.5, STEPPER, r.h - 3.0);
    well(g, r, 4.0)?;
    for (n, x) in [r.x, r.x + r.w - 26.0].into_iter().enumerate() {
        raised(g, rect(x, r.y, 26.0, r.h), 4.0)?;
        let (cx, cy, d) = (x + 13.0, r.y + r.h / 2.0, if n == 0 { 2.5 } else { -2.5 });
        g.polyline(&[(cx + d, cy - 4.5), (cx - d, cy), (cx + d, cy + 4.5)], 1.8, if more[n] { WHITE } else { FAINT })?;
    }
    g.text(value, rect(r.x + 28.0, r.y, r.w - 56.0, r.h), TEXT, Align::Center, WHITE)
}

/// Nome à esquerda e valor à direita, na mesma linha; o nome fica com o espaço que o valor deixar.
pub fn pair(g: &mut Gpu, r: Rect, name: &str, value: &str, font: Font, c: Color) -> Result<()> {
    let used = g.write(value, r, font, Align::Right, c)?;
    g.text(name, rect(r.x, r.y, r.w - used - 6.0, r.h), SMALL, Align::Left, DIM)
}
