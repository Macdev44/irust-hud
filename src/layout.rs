//! Onde cada bloco fica na tela, e o arquivo que guarda isso: uma linha por bloco, "radar 760 194 1 1" (x, y, tamanho, visível),
//! a língua, "language pt", quando não é a padrão, as opções mudadas, "radar.range 30", e os botões que mandam na lista do pit,
//! "button.0 1 5": a tecla, o controle e o botão nele.
use crate::{blocks::{BLOCKS, default_place, size}, gpu::{Rect, rect}, lang::{self, LANGS}, options, pit::Button};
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
    pub buttons: [Option<Button>; 4],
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
        let code = text.lines().find_map(|l| l.strip_prefix("language ")).map_or("", str::trim);
        lang::set(LANGS.iter().position(|w| w.code == code).unwrap_or(0));
        options::load(&text);
        let button = |k: usize| {
            let (pad, button) = text.lines().find_map(|l| l.strip_prefix(&format!("button.{k} ")))?.split_once(' ')?;
            Some((pad.parse().ok()?, button.trim().parse().ok().filter(|b| *b < 64)?))
        };
        Self { saved: BLOCKS.each_ref().map(|b| read(b.id)), buttons: std::array::from_fn(button), path }
    }

    pub fn save(&self) {
        let language = if lang::now() == 0 { String::new() } else { format!("language {}\n", lang::t().code) };
        let lines = BLOCKS.iter().zip(self.saved).filter_map(|(b, p)| p.map(|p| format!("{} {} {} {} {}\n", b.id, p.x, p.y, p.scale, p.visible as u8)));
        let buttons = self.buttons.iter().enumerate().filter_map(|(k, b)| b.map(|(pad, n)| format!("button.{k} {pad} {n}\n")));
        if let Err(e) = std::fs::write(&self.path, language + &lines.collect::<String>() + &options::save() + &buttons.collect::<String>()) {
            crate::log(&format!("Não consegui salvar as configurações: {e}"));
        }
    }

    pub fn place(&self, i: usize, (w, h): (f32, f32)) -> Place {
        let p = self.saved[i].unwrap_or_else(|| {
            let (x, y) = default_place(i, w, h);
            Place { x, y, scale: 1.0, visible: BLOCKS[i].on }
        });
        // Um pedaço do bloco sempre fica na tela, mesmo se a resolução mudou.
        let min = 40.0 - size(i).0 * p.scale;
        Place { x: p.x.min(w - 40.0).max(min), y: p.y.min(h - 40.0).max(0.0), ..p }
    }

    pub fn set(&mut self, i: usize, p: Place) {
        self.saved[i] = Some(p);
    }

    /// Onde fica o bloco i arrastado até (x, y): perto do meio da tela ou da borda de um vizinho, ele alinha.
    /// Devolve também onde passam as linhas de guia, a em pé (x) e a deitada (y).
    pub fn snap(&self, i: usize, (x, y): (f32, f32), screen: (f32, f32)) -> ((f32, f32), [Option<f32>; 2]) {
        if !options::on("all.snap") {
            return ((x, y), [None; 2]);
        }
        let me = self.area(i, screen);
        let others = || (0..BLOCKS.len()).filter(move |&k| k != i && self.place(k, screen).visible).map(|k| self.area(k, screen));
        let across = others().map(|b| [(b.x, b.w), (b.y, b.h)]);
        let down = others().map(|b| [(b.y, b.h), (b.x, b.w)]);
        let reach = screen.1 / 108.0; // 10 pixels numa tela de 1080
        let (x, up) = pull([(x, me.w), (y, me.h)], screen.0, reach, across);
        let (y, flat) = pull([(y, me.h), (x, me.w)], screen.1, reach, down);
        ((x, y), [up, flat])
    }

    /// Faz uma mudança no bloco i sem desmanchar o lugar dele: o que estava no meio continua no meio, o que estava perto da borda
    /// direita ou de baixo continua à mesma distância dela, e nada cresce para fora da tela.
    pub fn change(&mut self, i: usize, screen: (f32, f32), what: impl FnOnce(&mut Self)) {
        let was = self.area(i, screen);
        what(self);
        let now = self.area(i, screen);
        let shift = |(a, s): (f32, f32), (b, z): (f32, f32), limit: f32| {
            if (limit / 2.0 - a - s / 2.0).abs() < 0.5 {
                limit / 2.0 - b - z / 2.0
            } else if (limit - a - s).abs() <= 40.0 {
                a + s - b - z
            } else {
                ((a + s).max(limit) - b - z).min(0.0)
            }
        };
        let (dx, dy) = (shift((was.x, was.w), (now.x, now.w), screen.0), shift((was.y, was.h), (now.y, now.h), screen.1));
        if dx.abs().max(dy.abs()) >= 0.5 {
            let p = self.place(i, screen);
            self.set(i, Place { x: p.x + dx, y: p.y + dy, ..p });
        }
    }

    /// Todos os blocos no lugar, no tamanho e ligados como no começo. As opções ficam.
    pub fn reset(&mut self) {
        self.saved = Default::default();
    }

    /// Este bloco inteiro como no começo, só sem sumir da tela.
    pub fn restore(&mut self, i: usize, screen: (f32, f32)) {
        options::reset(BLOCKS[i].id);
        if BLOCKS[i].id == "pit" {
            self.buttons = [None; 4];
        }
        let visible = self.place(i, screen).visible;
        self.saved[i] = None;
        if visible != BLOCKS[i].on {
            self.set(i, Place { visible, ..self.place(i, screen) });
        }
    }

    /// Área que o bloco ocupa na tela.
    pub fn area(&self, i: usize, screen: (f32, f32)) -> Rect {
        let (p, (w, h)) = (self.place(i, screen), size(i));
        rect(p.x, p.y, w * p.scale, h * p.scale)
    }
}

/// Um eixo do alinhamento. Cada bloco é [(começo, tamanho) neste eixo, (começo, tamanho) no outro]; vale o encaixe mais perto.
fn pull([(at, size), (side, wide)]: [(f32, f32); 2], screen: f32, reach: f32, others: impl Iterator<Item = [(f32, f32); 2]>) -> (f32, Option<f32>) {
    let near = others.filter(|[_, (s, w)]| (s - side - wide).max(side - s - w) < reach * 10.0); // vizinho, não do outro lado da tela
    let edges = near.flat_map(|[(a, s), _]| [(a, a), (a + s - size, a + s)]);
    std::iter::once(((screen - size) / 2.0, screen / 2.0))
        .chain(edges)
        .filter(|(to, _)| (to - at).abs() < reach)
        .min_by(|a, b| (a.0 - at).abs().total_cmp(&(b.0 - at).abs()))
        .map_or((at, None), |(to, line)| (to, Some(line)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lugares_padrao_nao_se_cobrem() {
        let layout = Layout::load("nao-existe".into());
        for screen in [(1920.0, 1080.0), (1536.0, 864.0), (2560.0, 1440.0)] {
            let areas: Vec<Rect> = (0..BLOCKS.len()).map(|i| layout.area(i, screen)).collect();
            for (i, a) in areas.iter().enumerate() {
                assert!(a.x >= 0.0 && a.y >= 0.0 && a.x + a.w <= screen.0 && a.y + a.h <= screen.1, "{} sai da tela {screen:?}", BLOCKS[i].id);
                for (k, b) in areas.iter().enumerate().skip(i + 1) {
                    let apart = a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y;
                    assert!(apart, "{} em cima de {} em {screen:?}", BLOCKS[i].id, BLOCKS[k].id);
                }
            }
        }
    }

    #[test]
    fn opcoes_ficam_no_mesmo_arquivo_e_bloco_que_cresce_continua_na_tela() {
        let (path, screen) = (std::env::temp_dir().join("irust-teste-opcoes.txt"), (1920.0, 1080.0));
        std::fs::write(&path, "relative 24 860 1 1\ndelta 5 6 1.5 0\n").unwrap(); // arquivo da versão 2.0
        let mut a = Layout::load(path.clone());
        assert_eq!((a.place(4, screen).y, options::get("relative.side")), (860.0, 3.0));
        a.change(4, screen, |_| options::set("relative.side", 6.0)); // de 194 para 350 de altura
        assert_eq!((a.area(4, screen).h, a.place(4, screen).y), (350.0, 704.0));
        a.change(4, screen, |_| options::set("relative.side", 1.0));
        assert_eq!(a.place(4, screen).y, 964.0, "embaixo da tela, cresce e encolhe para cima");
        a.save();
        options::load("");
        let mut b = Layout::load(path.clone());
        assert_eq!((options::get("relative.side"), b.place(4, screen).y, b.place(2, screen).scale), (1.0, 964.0, 1.5));
        b.restore(4, screen);
        b.restore(2, screen);
        assert_eq!((options::get("relative.side"), b.place(4, screen).y), (3.0, 862.0));
        assert_eq!((b.place(2, screen).x, b.place(2, screen).scale, b.place(2, screen).visible), (760.0, 1.0, false), "desligado continua desligado");
        b.reset();
        options::set("map.line", 2.0);
        b.reset();
        assert_eq!(options::get("map.line"), 2.0, "restaurar posições não apaga as opções");
        options::load("");
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn alinha_com_o_meio_de_qualquer_tela() {
        options::load("");
        for (w, h) in [(1920.0, 1080.0), (1536.0, 864.0), (2560.0, 1080.0), (5120.0, 1440.0), (3840.0, 2160.0), (1080.0, 1920.0)] {
            let mut l = Layout::load("nao-existe".into());
            for i in 1..BLOCKS.len() {
                l.set(i, Place { visible: false, ..l.place(i, (w, h)) });
            }
            let (bw, bh) = size(0);
            let middle = ((w - bw) / 2.0, (h - bh) / 2.0);
            let (reach, guides) = (h / 108.0, [Some(w / 2.0), Some(h / 2.0)]);
            for by in [-0.9, 0.0, 0.9] {
                assert_eq!(l.snap(0, (middle.0 + by * reach, middle.1 - by * reach), (w, h)), (middle, guides), "{w}x{h}");
            }
            let away = (middle.0 + 1.1 * reach, middle.1 - 1.1 * reach);
            assert_eq!(l.snap(0, away, (w, h)), (away, [None; 2]), "mais longe que isso fica onde o mouse deixou");
        }
    }

    #[test]
    fn alinha_com_o_vizinho_de_outro_tamanho() {
        options::load("");
        let screen = (1920.0, 1080.0);
        let mut l = Layout::load("nao-existe".into());
        for i in 0..BLOCKS.len() {
            l.set(i, Place { x: 0.0, y: 0.0, scale: 1.0, visible: false });
        }
        l.set(7, Place { x: 300.0, y: 400.0, scale: 1.0, visible: true }); // mapa: 240 x 240
        let (w, h) = size(2);
        let right = 300.0 + 240.0 + 24.0;
        assert_eq!(l.snap(2, (right, 406.0), screen), ((right, 400.0), [None, Some(400.0)]), "em cima");
        assert_eq!(l.snap(2, (right, 640.0 - h - 6.0), screen), ((right, 640.0 - h), [None, Some(640.0)]), "embaixo");
        assert_eq!(l.snap(2, (305.0, 660.0), screen), ((300.0, 660.0), [Some(300.0), None]), "empilhado, pela esquerda");
        assert_eq!(l.snap(2, (540.0 - w + 5.0, 660.0), screen), ((540.0 - w, 660.0), [Some(540.0), None]), "empilhado, pela direita");
        assert_eq!(l.snap(2, (right, 395.0 + 20.0), screen).1, [None; 2], "passou do ponto, solta");
        assert_eq!(l.snap(2, (1200.0, 406.0), screen).1, [None; 2], "longe do vizinho não alinha");
        l.set(7, Place { scale: 1.5, ..l.place(7, screen) });
        assert_eq!(l.snap(2, (700.0, 760.0 - h + 6.0), screen).0, (700.0, 760.0 - h), "vale o tamanho que está na tela");
        l.set(7, Place { visible: false, ..l.place(7, screen) });
        assert_eq!(l.snap(2, (right, 406.0), screen).1, [None; 2], "desligado não conta");
        l.set(7, Place { visible: true, ..l.place(7, screen) });
        options::set("all.snap", 0.0);
        assert_eq!(l.snap(2, (right, 406.0), screen), ((right, 406.0), [None; 2]), "dá para desligar");
        options::load("");
    }

    #[test]
    fn mudar_o_tamanho_nao_tira_do_meio() {
        options::load("");
        let screen = (1920.0, 1080.0);
        let mut l = Layout::load("nao-existe".into());
        let (w, h) = size(2);
        l.set(2, Place { x: (1920.0 - w) / 2.0, y: (1080.0 - h) / 2.0, scale: 1.0, visible: true });
        let middle = |l: &Layout| {
            let a = l.area(2, screen);
            (a.x + a.w / 2.0, a.y + a.h / 2.0)
        };
        l.change(2, screen, |l| l.set(2, Place { scale: 1.5, ..l.place(2, screen) }));
        assert_eq!(middle(&l), (960.0, 540.0));
        l.change(2, screen, |_| options::set("delta.length", 2.0));
        assert_eq!(middle(&l), (960.0, 540.0));
        l.set(2, Place { x: 100.0, y: 100.0, scale: 1.0, visible: true });
        l.change(2, screen, |l| l.set(2, Place { scale: 1.5, ..l.place(2, screen) }));
        assert_eq!((l.place(2, screen).x, l.place(2, screen).y), (100.0, 100.0), "fora do meio, cresce a partir do canto");
        options::load("");
    }

    #[test]
    fn guarda_e_recupera_posicoes() {
        let path = std::env::temp_dir().join("irust-teste-layout.txt");
        let screen = (1920.0, 1080.0);
        let _ = std::fs::remove_file(&path);
        let mut a = Layout::load(path.clone());
        assert_eq!((a.place(0, screen).x, a.place(0, screen).y.round(), a.place(0, screen).visible), (885.0, 194.0, true));
        a.set(2, Place { x: 10.5, y: 20.0, scale: 1.25, visible: false });
        a.set(3, Place { x: 5000.0, y: -50.0, scale: 1.0, visible: true });
        lang::set(7);
        a.save();
        lang::set(0);
        let mut b = Layout::load(path.clone());
        assert_eq!(b.place(2, screen), Place { x: 10.5, y: 20.0, scale: 1.25, visible: false });
        assert_eq!((b.place(3, screen).x, b.place(3, screen).y), (1880.0, 0.0), "volta para dentro da tela");
        assert_eq!(lang::t().code, "pt");
        b.reset();
        b.save();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "language pt\n", "restaurar posições não troca a língua");
        assert_eq!(b.place(2, screen).x, 760.0);
        std::fs::write(&path, "radar x y\ndelta 1 2 NaN 1\nlixo\nlanguage xx\n").unwrap();
        assert_eq!(Layout::load(path.clone()).place(0, screen).x, 885.0, "arquivo estragado vale o padrão");
        assert_eq!(lang::t().code, "en");
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn guarda_os_botoes_da_lista_do_pit() {
        let path = std::env::temp_dir().join(format!("hud-iracing-botoes-{}.txt", std::process::id()));
        std::fs::write(&path, "button.0 1 5\nbutton.1 0 34\nbutton.2 0 99\nbutton.3 x\n").unwrap();
        let mut l = Layout::load(path.clone());
        assert_eq!(l.buttons, [Some((1, 5)), Some((0, 34)), None, None], "o que não faz sentido fica de fora");
        l.save();
        assert_eq!(Layout::load(path.clone()).buttons, l.buttons);
        l.restore(BLOCKS.iter().position(|b| b.id == "pit").unwrap(), (1920.0, 1080.0));
        assert_eq!(l.buttons, [None; 4]);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn mudar_e_voltar_nao_tira_da_borda() {
        let (screen, find) = ((1920.0, 1080.0), |id| BLOCKS.iter().position(|b| b.id == id).unwrap());
        for (block, option, other, back) in [("cluster", "cluster.shape", 1.0, 0.0), ("cluster", "cluster.fuel", 0.0, 1.0), ("relative", "relative.side", 6.0, 3.0)] {
            let (i, mut l) = (find(block), Layout::load("nao-existe".into()));
            let r = l.area(i, screen);
            l.set(i, Place { x: screen.0 - r.w, y: screen.1 - r.h, scale: 1.0, visible: true }); // no canto de baixo, à direita
            let was = l.area(i, screen);
            l.change(i, screen, |_| options::set(option, other));
            let now = l.area(i, screen);
            assert_eq!((now.x + now.w, now.y + now.h), screen, "{option}: continua encostado");
            l.change(i, screen, |_| options::set(option, back));
            let now = l.area(i, screen);
            assert_eq!((now.x, now.y, now.w, now.h), (was.x, was.y, was.w, was.h), "{option}: volta ao mesmo lugar");
        }
    }
}
