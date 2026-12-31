//! O traçado da pista. Quase todas já vêm no programa: o meio da pista no desenho do próprio iRacing. Nas outras ele descobre
//! andando: soma velocidade e direção do carro ao longo de uma volta.
use crate::logic::{Frame, Session, advance, wrap};
use std::path::{Path, PathBuf};

const POINTS: usize = 256;
/// 512 bytes por pista: o número dela e 255 passos (x, y), de um ponto da volta ao seguinte. Feito por tools/maps.py.
static MAPS: &[u8] = include_bytes!("maps.bin");
/// 80 bytes por pit, da entrada até a saída: número da pista, onde começa e acaba na volta (u16), o primeiro ponto e o tamanho
/// do passo na escala do mapa (f32), e 31 passos.
static PITS: &[u8] = include_bytes!("pits.bin");
const MAX_GAP: f64 = 0.05; // quanto o fim pode ficar longe do começo, em relação à volta

#[derive(Default)]
pub struct Track {
    /// Pontos igualmente espaçados na volta, cabendo num quadrado de lado 1 com centro em (0, 0). Vazio = ainda não conheço.
    pub shape: Vec<(f32, f32)>,
    /// Da entrada até a saída do pit, no mesmo quadrado. Vazio = não conheço.
    pub pit: Vec<(f32, f32)>,
    pit_at: (f64, f64), // onde ele começa e acaba na volta
    line: Option<f64>,  // onde começa o limite de velocidade, visto quando um carro entra no box
    lap: Vec<(f64, f64, f64)>, // (ponto da volta, leste, sul) em metros desde a linha de chegada
    at: (f64, f64),
    prev: Option<(f64, f64)>,
}

impl Track {
    /// O desenho que veio pronto; se não há, o que foi aprendido antes nesta pista.
    pub fn of(dir: Option<&Path>, s: &Session) -> Self {
        let track = match (ready(id(s)), dir) {
            (Some(track), _) => track,
            (None, Some(dir)) => Self::load(&file(dir, s)),
            (None, None) => Self::default(),
        };
        let line = dir.and_then(|dir| std::fs::read_to_string(line_file(dir, s)).ok()?.trim().parse().ok());
        Self { line: line.filter(|x| (0.0..1.0).contains(x)), ..track }
    }

    /// Onde começa o limite do pit, na volta, e se é certo. Até alguém entrar no box vale o começo do desenho, que pode estar antes ou depois dele.
    pub fn entry(&self) -> Option<(f64, bool)> {
        self.line.map(|x| (x, true)).or_else(|| (!self.pit.is_empty()).then_some((self.pit_at.0, false)))
    }

    /// Aprende onde começa o limite com qualquer carro que passe por ele. Verdadeiro quando muda o que se sabia.
    pub fn learn_entry(&mut self, before: &Frame, now: &Frame) -> bool {
        let entered = before.cars.iter().zip(&now.cars).find(|(a, b)| !a.pit && b.pit && a.in_world && b.in_world && (0.0..0.005).contains(&wrap(b.pct - a.pct)));
        let Some((a, b)) = entered else { return false };
        let line = (a.pct + wrap(b.pct - a.pct) / 2.0).rem_euclid(1.0);
        if self.line.is_some_and(|x| wrap(x - line).abs() < 0.001) {
            return false;
        }
        self.line = Some(line);
        true
    }

    pub fn save_entry(&self, dir: &Path, s: &Session) {
        let Some(line) = self.line else { return };
        if let Err(e) = std::fs::create_dir_all(dir).and_then(|_| std::fs::write(line_file(dir, s), format!("{line:.5}"))) {
            crate::log(&format!("Não consegui salvar a entrada do pit: {e}"));
        }
    }

    /// Verdadeiro quando acabou de descobrir o traçado.
    pub fn update(&mut self, t: &Frame, s: &Session) -> bool {
        if !self.shape.is_empty() {
            return false;
        }
        let (step, prev) = (advance(self.prev, t).filter(|_| !t.on_pit), self.prev.replace((t.pct, t.time)));
        let (Some(step), Some((pct, time))) = (step, prev) else {
            self.lap.clear(); // box, guincho ou outra sessão: recomeça na próxima passagem pela linha
            return false;
        };
        // north cresce no sentido horário a partir do norte; vy é positivo para a esquerda do carro.
        let ((sin, cos), dt) = (t.north.sin_cos(), t.time - time);
        let (east, south) = ((t.vx * sin - t.vy * cos) * dt, -(t.vx * cos + t.vy * sin) * dt);
        if step > 0.0 && t.pct < pct {
            let part = (1.0 - pct) / step;
            let end = (self.at.0 + east * part, self.at.1 + south * part);
            let lap = std::mem::replace(&mut self.lap, vec![(0.0, 0.0, 0.0)]);
            self.at = (east * (1.0 - part), south * (1.0 - part));
            if lap.len() > POINTS / 2 && end.0.hypot(end.1) < s.track_len * MAX_GAP {
                self.shape = close(lap, end);
                return true;
            }
        } else if let Some(last) = self.lap.last() {
            self.at = (self.at.0 + east, self.at.1 + south);
            if t.pct > last.0 {
                self.lap.push((t.pct, self.at.0, self.at.1));
            }
        }
        false
    }

    /// Onde fica um ponto da volta no desenho.
    pub fn point(&self, pct: f64) -> (f32, f32) {
        let n = self.shape.len();
        let at = pct.rem_euclid(1.0) * n as f64;
        between(self.shape[at as usize % n], self.shape[(at as usize + 1) % n], at.fract() as f32)
    }

    /// Onde fica no pit quem está neste ponto da volta.
    pub fn pit_point(&self, pct: f64) -> Option<(f32, f32)> {
        let last = self.pit.len().checked_sub(1)?;
        let (from, to) = self.pit_at;
        let (past, len) = ((pct - from).rem_euclid(1.0), (to - from).rem_euclid(1.0));
        let part = match past / len.max(1e-6) {
            part if part <= 1.0 => part,
            _ => (past - len < 1.0 - past) as i32 as f64, // fora dele: a ponta mais perto
        };
        let at = part * last as f64;
        Some(between(self.pit[at as usize], self.pit[(at as usize + 1).min(last)], at.fract() as f32))
    }

    fn load(path: &Path) -> Self {
        let shape: Vec<(f32, f32)> = std::fs::read_to_string(path)
            .unwrap_or_default() // pista nova: sem arquivo
            .lines()
            .filter_map(|l| {
                let (x, y) = l.split_once(' ')?;
                Some((x.parse().ok()?, y.parse().ok()?))
            })
            .filter(|(x, y): &(f32, f32)| x.abs() <= 0.5 && y.abs() <= 0.5)
            .collect();
        Self { shape: if shape.len() == POINTS { shape } else { vec![] }, ..Self::default() }
    }

    pub fn save(&self, path: &Path) {
        let text: String = self.shape.iter().map(|(x, y)| format!("{x:.4} {y:.4}\n")).collect();
        if let Err(e) = std::fs::create_dir_all(path.parent().unwrap_or(path)).and_then(|_| std::fs::write(path, text)) {
            crate::log(&format!("Não consegui salvar o mapa: {e}"));
        }
    }
}

/// O número que o iRacing dá à pista.
fn id(s: &Session) -> &str {
    s.key.split('|').next().unwrap_or("")
}

/// O arquivo de cada pista.
pub fn file(dir: &Path, s: &Session) -> PathBuf {
    dir.join(format!("{}.txt", id(s).chars().filter(char::is_ascii_alphanumeric).collect::<String>()))
}

fn line_file(dir: &Path, s: &Session) -> PathBuf {
    file(dir, s).with_extension("pit")
}

fn between(a: (f32, f32), b: (f32, f32), part: f32) -> (f32, f32) {
    (a.0 + (b.0 - a.0) * part, a.1 + (b.1 - a.1) * part)
}

fn ready(id: &str) -> Option<Track> {
    let id = id.parse::<u16>().ok()?.to_le_bytes();
    let map = MAPS.as_chunks::<{ 2 * POINTS }>().0.iter().find(|m| m[..2] == id)?;
    let mut points = smooth(&walk((0.0, 0.0), 1.0, &map[2..]));
    let mut pit_at = (0.0, 0.0);
    if let Some(pit) = PITS.as_chunks::<80>().0.iter().find(|p| p[..2] == id) {
        let pct = |i: usize| u16::from_le_bytes([pit[i], pit[i + 1]]) as f64 / 65535.0;
        let real = |i: usize| f32::from_le_bytes([pit[i], pit[i + 1], pit[i + 2], pit[i + 3]]) as f64;
        pit_at = (pct(2), pct(4));
        points.extend(walk((real(6), real(10)), real(14), &pit[18..]));
    }
    let mut shape = fit(&points); // juntos, para o pit também caber no quadrado
    let pit = shape.split_off(2 * POINTS);
    Some(Track { shape, pit, pit_at, ..Track::default() })
}

fn walk(from: (f64, f64), size: f64, steps: &[u8]) -> Vec<(f64, f64)> {
    let mut points = vec![from];
    for step in steps.as_chunks::<2>().0 {
        let (x, y) = points[points.len() - 1];
        points.push((x + step[0] as i8 as f64 * size, y + step[1] as i8 as f64 * size));
    }
    points
}

/// Mais um ponto no meio de cada intervalo, na curva que passa pelos vizinhos (Catmull-Rom): sem ele a linha corta
/// caminho nas curvas fechadas, e aqui sai de graça no tamanho do programa.
pub fn smooth(p: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let n = p.len();
    let mid = |[a, b, c, d]: [f64; 4]| (9.0 * (b + c) - a - d) / 16.0;
    let around = |i: usize| [i + n - 1, i, i + 1, i + 2].map(|k| p[k % n]);
    (0..n).flat_map(|i| [p[i], (mid(around(i).map(|q| q.0)), mid(around(i).map(|q| q.1)))]).collect()
}

/// Espalha pela volta toda o pequeno erro que sobrou no fim.
fn close(mut lap: Vec<(f64, f64, f64)>, end: (f64, f64)) -> Vec<(f32, f32)> {
    lap.push((1.0, end.0, end.1));
    let points: Vec<(f64, f64)> = (0..POINTS)
        .map(|i| {
            let pct = i as f64 / POINTS as f64;
            let k = lap.partition_point(|p| p.0 <= pct).clamp(1, lap.len() - 1);
            let (a, b) = (lap[k - 1], lap[k]);
            let part = (pct - a.0) / (b.0 - a.0);
            (a.1 + (b.1 - a.1) * part - end.0 * pct, a.2 + (b.2 - a.2) * part - end.1 * pct)
        })
        .collect();
    fit(&points)
}

/// Encaixa o desenho no quadrado.
fn fit(points: &[(f64, f64)]) -> Vec<(f32, f32)> {
    let range = |pick: fn(&(f64, f64)) -> f64| points.iter().map(pick).fold((f64::MAX, f64::MIN), |r, x| (r.0.min(x), r.1.max(x)));
    let (x, y) = (range(|p| p.0), range(|p| p.1));
    let size = (x.1 - x.0).max(y.1 - y.0).max(1.0);
    points.iter().map(|p| (((p.0 - (x.0 + x.1) / 2.0) / size) as f32, ((p.1 - (y.0 + y.1) / 2.0) / size) as f32)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    // Pista em L, de 3 km, percorrida a 50 m/s, com a frente do carro um pouco torta em relação ao movimento.
    fn drive(laps: f64, drift: f64) -> Track {
        let corners: [(f64, f64); 7] = [(0.0, 0.0), (0.0, -500.0), (500.0, -500.0), (500.0, -1000.0), (-500.0, -1000.0), (-500.0, 0.0), (0.0, 0.0)];
        let (s, mut track) = (Session { key: "7|mx5".into(), track_len: 4000.0, ..Session::default() }, Track::default());
        for i in 0..(laps * 80.0 * 60.0) as usize {
            let (time, mut m) = (i as f64 / 60.0, (i as f64 / 60.0 * 50.0 + 3900.0) % 4000.0);
            let pct = m / 4000.0;
            let side = corners.windows(2).find(|c| {
                let len = (c[1].0 - c[0].0).hypot(c[1].1 - c[0].1);
                m -= len;
                m < 0.0
            });
            let c = side.unwrap();
            let heading = (c[1].0 - c[0].0).atan2(-(c[1].1 - c[0].1)); // para o leste e para o norte
            let slip: f64 = 0.1;
            track.update(&Frame { on_track: true, time, pct, vx: 50.0 * slip.cos() + drift, vy: 50.0 * slip.sin(), north: (heading + slip).rem_euclid(TAU), ..Frame::default() }, &s);
        }
        track
    }

    fn at(id: u16) -> Session {
        Session { key: format!("{id}|mx5"), ..Session::default() }
    }

    #[test]
    fn mapa_do_iracing_vem_pronto_e_vale_mais_que_o_aprendido() {
        let dir = std::env::temp_dir().join(format!("hud-mapas-{}", std::process::id()));
        for id in [353, 9999] {
            drive(1.2, 0.0).save(&file(&dir, &at(id)));
        }
        let (lime, learned) = (Track::of(Some(&dir), &at(353)), Track::of(Some(&dir), &at(9999)));
        std::fs::remove_dir_all(&dir).unwrap();
        // Lime Rock: a reta vai para a esquerda, embaixo, e a volta segue no sentido horário
        let (a, b, c) = (lime.point(0.0), lime.point(0.05), lime.point(0.5));
        assert!(a.1 > 0.2 && b.0 < a.0 - 0.05 && (b.1 - a.1).abs() < 0.05 && c.1 < 0.0, "{a:?} {b:?} {c:?}");
        assert!((learned.point(0.0).1 - 0.5).abs() < 0.02, "pista sem desenho usa a volta guardada");
        assert!(Track::of(None, &at(353)).shape.len() == 2 * POINTS && Track::of(None, &at(9999)).shape.is_empty());
    }

    #[test]
    fn todos_os_mapas_prontos_sao_validos() {
        let ids: Vec<u16> = MAPS.chunks(2 * POINTS).map(|m| u16::from_le_bytes([m[0], m[1]])).collect();
        assert!(ids.len() > 400 && ids.is_sorted_by(|a, b| a < b));
        for id in ids {
            let Track { shape, pit, .. } = Track::of(None, &at(id));
            let size = |pick: fn(&(f32, f32)) -> f32| shape.iter().chain(&pit).map(pick).fold(0.0, |m, x| x.abs().max(m));
            assert!(shape.len() == 2 * POINTS && (size(|p| p.0).max(size(|p| p.1)) - 0.5).abs() < 1e-5, "pista {id}");
            let gap = (shape[0].0 - shape[2 * POINTS - 2].0).hypot(shape[0].1 - shape[2 * POINTS - 2].1);
            assert!(gap < 0.04, "a pista {id} não fecha: {gap}");
        }
    }

    #[test]
    fn o_pit_vai_da_entrada_ate_a_saida() {
        let ids: Vec<u16> = PITS.chunks(80).map(|p| u16::from_le_bytes([p[0], p[1]])).collect();
        assert!(ids.len() > 400 && ids.is_sorted_by(|a, b| a < b));
        let far = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).hypot(a.1 - b.1);
        // Lime Rock: sai da pista antes da linha de chegada, corre ao lado da reta e volta depois dela
        let t = Track::of(None, &at(353));
        assert!(t.pit.len() == 32 && t.pit_at.0 > 0.8 && t.pit_at.1 < 0.15, "{:?}", t.pit_at);
        let ends = [t.pit_at.0, t.pit_at.1].map(|pct| far(t.pit_point(pct).unwrap(), t.point(pct)));
        assert!(ends.iter().all(|d| *d < 0.01), "as pontas ficam na pista: {ends:?}");
        assert!((0.02..0.06).contains(&far(t.pit_point(0.0).unwrap(), t.point(0.0))), "ao lado da reta");
        assert_eq!((t.pit_point(0.2), t.pit_point(0.8)), (Some(t.pit[31]), Some(t.pit[0])), "fora dele, a ponta mais perto");
        assert_eq!(Track::default().pit_point(0.0), None);
    }

    #[test]
    fn a_curva_passa_pelos_pontos_sem_cortar_caminho() {
        let circle = |n: usize| (0..n).map(|i| (i as f64 * TAU / n as f64).sin_cos()).collect::<Vec<_>>();
        let p = smooth(&circle(16));
        assert!(p.len() == 32 && p.iter().step_by(2).eq(&circle(16)));
        let off = p.iter().map(|q| (1.0 - q.0.hypot(q.1)).abs()).fold(0.0, f64::max);
        assert!(off < 0.002, "a reta entre os pontos erraria 0,019; a curva errou {off}");
    }

    #[test]
    fn descobre_o_tracado_em_uma_volta() {
        assert!(drive(0.9, 0.0).shape.is_empty(), "volta incompleta");
        let track = drive(1.2, 0.0);
        // a linha de chegada fica no canto de baixo, no meio; o traçado sobe, vira à direita, sobe e volta pela esquerda
        for (pct, x, y) in [(0.0, 0.0, 0.5), (0.125, 0.0, 0.0), (0.25, 0.5, 0.0), (0.375, 0.5, -0.5), (0.625, -0.5, -0.5), (0.875, -0.5, 0.5)] {
            let p = track.point(pct);
            assert!((p.0 - x).abs() < 0.02 && (p.1 - y).abs() < 0.02, "em {pct}: {p:?}, e não ({x}, {y})");
        }
    }

    #[test]
    fn pequeno_erro_e_espalhado_e_erro_grande_nao_vira_mapa() {
        let p = drive(1.2, 0.0).point(0.999);
        assert!((p.0 - 0.0).abs() < 0.02 && (p.1 - 0.5).abs() < 0.02, "fecha na linha: {p:?}");
        let mut t = drive(0.0, 0.0);
        let s = Session { track_len: 4000.0, ..Session::default() };
        for i in 0..9600 {
            t.update(&Frame { on_track: true, time: i as f64 / 60.0, pct: (i as f64 / 4800.0 + 0.9).fract(), vx: 50.0, ..Frame::default() }, &s);
        }
        assert!(t.shape.is_empty(), "sempre em frente não fecha a volta");
    }

    #[test]
    fn aprende_onde_comeca_o_limite_do_pit() {
        use crate::logic::CarFrame;
        let dir = std::env::temp_dir().join(format!("hud-iracing-pit-{}", std::process::id()));
        let s = Session { key: "1|x".into(), track_len: 3000.0, ..Session::default() };
        let mut track = Track::of(Some(&dir), &s);
        assert!(track.entry().is_some_and(|e| !e.1), "até lá, o começo do desenho, como estimativa");
        let at = |pct, pit, in_world| Frame { cars: vec![CarFrame::default(), CarFrame { pct, pit, in_world, ..CarFrame::default() }], ..Frame::default() };
        assert!(!track.learn_entry(&at(0.2, false, true), &at(0.95, true, true)), "guincho para o box");
        assert!(!track.learn_entry(&at(0.95, false, false), &at(0.95, true, true)), "apareceu na vaga");
        assert!(!track.learn_entry(&at(0.02, true, true), &at(0.0201, false, true)), "saindo");
        assert!(track.learn_entry(&at(0.8999, false, true), &at(0.9001, true, true)));
        assert!(!track.learn_entry(&at(0.8998, false, true), &at(0.9, true, true)), "o seguinte só confirma");
        track.save_entry(&dir, &s);
        assert_eq!(Track::of(Some(&dir), &s).entry(), Some((0.9, true)));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn guarda_e_le_o_mapa() {
        let (track, dir) = (drive(1.2, 0.0), std::env::temp_dir().join("irust-teste-mapas"));
        let path = file(&dir, &Session { key: "../7|mx5".into(), ..Session::default() });
        assert_eq!(path, dir.join("7.txt"));
        track.save(&path);
        let back = Track::load(&path);
        assert!(back.shape.len() == POINTS && (back.shape[40].0 - track.shape[40].0).abs() < 0.001);
        std::fs::write(&path, "1 2\nlixo\n").unwrap();
        assert!(Track::load(&path).shape.is_empty(), "arquivo estragado");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
