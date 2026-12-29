//! Onde cada bloco fica na tela, e o arquivo que guarda isso: uma linha por bloco, "radar 760 194 1 1" (x, y, tamanho, visível).
use crate::{blocks::{BLOCKS, default_place}, gpu::{Rect, rect}};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub x: f32,
    pub y: f32,
    pub scale: f32,
    pub visible: bool,
}

pub struct Layout {
    path: PathBuf,
    saved: [Option<Place>; BLOCKS.len()], // None = lugar padrão
}

impl Layout {
    pub fn load(path: PathBuf) -> Self {
        let text = std::fs::read_to_string(&path).unwrap_or_default(); // primeira vez: sem arquivo
        let read = |id: &str| {
            let line = text.lines().find_map(|l| l.strip_prefix(id)?.strip_prefix(' '))?;
            let v: Vec<f32> = line.split_whitespace().filter_map(|x| x.parse().ok()).filter(|x: &f32| x.is_finite()).collect();
            let [x, y, scale, visible] = v[..] else { return None };
            Some(Place { x, y, scale: scale.clamp(0.5, 2.0), visible: visible != 0.0 })
        };
        Self { saved: BLOCKS.each_ref().map(|b| read(b.id)), path }
    }

    pub fn save(&self) {
        let lines = BLOCKS.iter().zip(self.saved).filter_map(|(b, p)| p.map(|p| format!("{} {} {} {} {}\n", b.id, p.x, p.y, p.scale, p.visible as u8)));
        if let Err(e) = std::fs::write(&self.path, lines.collect::<String>()) {
            crate::log(&format!("Não consegui salvar as posições: {e}"));
        }
    }

    pub fn place(&self, i: usize, (w, h): (f32, f32)) -> Place {
        let p = self.saved[i].unwrap_or_else(|| {
            let (x, y) = default_place(i, w, h);
            Place { x, y, scale: 1.0, visible: true }
        });
        // Um pedaço do bloco sempre fica na tela, mesmo se a resolução mudou.
        let min = 40.0 - BLOCKS[i].w * p.scale;
        Place { x: p.x.min(w - 40.0).max(min), y: p.y.min(h - 40.0).max(0.0), ..p }
    }

    pub fn set(&mut self, i: usize, p: Place) {
        self.saved[i] = Some(p);
    }

    pub fn reset(&mut self) {
        self.saved = Default::default();
    }

    /// Área que o bloco ocupa na tela.
    pub fn area(&self, i: usize, screen: (f32, f32)) -> Rect {
        let p = self.place(i, screen);
        rect(p.x, p.y, BLOCKS[i].w * p.scale, BLOCKS[i].h * p.scale)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guarda_e_recupera_posicoes() {
        let path = std::env::temp_dir().join("hud-iracing-teste-layout.txt");
        let screen = (1920.0, 1080.0);
        let _ = std::fs::remove_file(&path);
        let mut a = Layout::load(path.clone());
        assert_eq!((a.place(0, screen).x, a.place(0, screen).y.round(), a.place(0, screen).visible), (885.0, 194.0, true));
        a.set(2, Place { x: 10.5, y: 20.0, scale: 1.25, visible: false });
        a.set(3, Place { x: 5000.0, y: -50.0, scale: 1.0, visible: true });
        a.save();
        let mut b = Layout::load(path.clone());
        assert_eq!(b.place(2, screen), Place { x: 10.5, y: 20.0, scale: 1.25, visible: false });
        assert_eq!((b.place(3, screen).x, b.place(3, screen).y), (1880.0, 0.0), "volta para dentro da tela");
        b.reset();
        assert_eq!(b.place(2, screen).x, 830.0);
        std::fs::write(&path, "radar x y\ndelta 1 2 NaN 1\nlixo\n").unwrap();
        assert_eq!(Layout::load(path.clone()).place(0, screen).x, 885.0, "arquivo estragado vale o padrão");
        std::fs::remove_file(path).unwrap();
    }
}
