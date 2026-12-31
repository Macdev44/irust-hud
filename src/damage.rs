//! Onde o carro bateu. O iRacing só diz se ele precisa de reparo, não onde: o lugar sai do tranco que a batida dá na
//! velocidade e no giro do carro. É uma estimativa.
use crate::logic::{Frame, wrap};

const HIT_MS2: f64 = 36.0; // tranco que freada, curva e zebra não dão: numa corrida gravada o maior foi de 13
const HIT_MS: f64 = 0.7; // e quanto ele muda a velocidade num quadro; na mesma corrida, até 0,53
const CALM_S: f64 = 0.1; // em quanto tempo a aceleração de antes é esquecida
const FORGET_S: f64 = 10.0; // toque sem nada para reparar some
const SPIN: f64 = 1.6; // m²: quanto o carro resiste a girar, dividido pelo peso
const HALF: (f64, f64) = (2.3, 0.95); // meio comprimento e meia largura, em metros
pub const HEAVY: f64 = 8.0; // m/s: batida forte

pub const OPTIONAL: u32 = 0x100;
pub const REQUIRED: u32 = 0x80;

#[derive(Default)]
pub struct Damage {
    /// Força das batidas em cada parte, em m/s: da frente para trás e da esquerda para a direita. A do meio não existe.
    pub zones: [f64; 9],
    last: Option<Moment>,
    hit: Option<(f64, f64, f64)>, // a batida que está acontecendo: empurrão para a frente, para a esquerda, e giro
    /// A última batida sentida: quando, o empurrão com o giro, e a parte do carro.
    pub felt: Option<(f64, (f64, f64, f64), usize)>,
}

#[derive(Clone, Copy, Default)]
struct Moment {
    time: f64,
    pct: f64,
    v: (f64, f64), // para a frente e para a esquerda
    north: f64,
    turn: f64, // rad/s, positivo para a esquerda
    calm: (f64, f64), // a aceleração de antes
    warnings: u32,
}

impl Damage {
    pub fn any(&self) -> bool {
        self.zones.iter().any(|z| *z > 0.0)
    }

    pub fn update(&mut self, t: &Frame, track_len: f64) {
        let mut now = Moment { time: t.time, pct: t.pct, v: (t.vx, t.vy), north: t.north, warnings: t.warnings & (OPTIONAL | REQUIRED), ..Moment::default() };
        let Some(was) = self.last.replace(now) else { return };
        let dt = now.time - was.time;
        if dt == 0.0 {
            self.last = Some(was);
            return;
        }
        if dt < 0.0 || (was.warnings != 0 && now.warnings == 0) {
            *self = Self { last: self.last, ..Self::default() }; // outra sessão, ou acabou de ser consertado
            return;
        }
        if now.warnings == 0 && self.felt.is_none_or(|f| now.time - f.0 > FORGET_S) {
            self.zones = [0.0; 9];
        }
        let far = was.v.0.hypot(was.v.1).max(t.vx.hypot(t.vy)) * dt * 2.0 + 5.0;
        if dt > 0.1 || (wrap(now.pct - was.pct) * track_len).abs() > far {
            self.hit = None; // voltou para o carro, ou foi levado para outro lugar: não é batida
            return;
        }
        // O carro gira junto com os eixos em que a velocidade é medida; north cresce no sentido horário.
        now.turn = -wrap((now.north - was.north) / std::f64::consts::TAU) * std::f64::consts::TAU / dt;
        let mean = ((now.v.0 + was.v.0) / 2.0, (now.v.1 + was.v.1) / 2.0);
        let acc = ((now.v.0 - was.v.0) / dt - now.turn * mean.1, (now.v.1 - was.v.1) / dt + now.turn * mean.0);
        let push = ((acc.0 - was.calm.0) * dt, (acc.1 - was.calm.1) * dt);
        if push.0.hypot(push.1) >= HIT_MS.max(HIT_MS2 * dt) {
            let h = self.hit.unwrap_or_default();
            self.hit = Some((h.0 + push.0, h.1 + push.1, h.2 + now.turn - was.turn));
            now.calm = was.calm;
        } else {
            if let Some(h) = self.hit.take() {
                self.zones[zone(h)] += h.0.hypot(h.1);
                self.felt = Some((now.time, h, zone(h)));
            }
            let part = (dt / CALM_S).min(1.0);
            now.calm = (was.calm.0 + (acc.0 - was.calm.0) * part, was.calm.1 + (acc.1 - was.calm.1) * part);
        }
        self.last = Some(now);
    }
}

/// Em que parte do carro foi a batida. A força passa por uma linha que se conhece pelo giro que ela causou; o ponto é
/// onde essa linha entra no carro, do lado de onde veio o empurrão.
fn zone((x, y, turn): (f64, f64, f64)) -> usize {
    let len = x.hypot(y).max(1e-9);
    let (ux, uy) = (x / len, y / len);
    let arm = SPIN * turn / len;
    let from = ((arm * uy).clamp(-HALF.0, HALF.0), (-arm * ux).clamp(-HALF.1, HALF.1));
    let room = |at: f64, u: f64, half: f64| if u.abs() < 1e-9 { f64::MAX } else { (at + half * u.signum()) / u };
    let back = room(from.0, ux, HALF.0).min(room(from.1, uy, HALF.1));
    let (px, py) = ((from.0 - ux * back) / HALF.0, (from.1 - uy * back) / HALF.1);
    let third = |v: f64, edge: f64| if v > edge { 0 } else if v < -edge { 2 } else { 1 };
    match third(px, 0.5) * 3 + third(py, 0.45) {
        4 => if px.abs() > py.abs() { if px > 0.0 { 1 } else { 7 } } else if py > 0.0 { 3 } else { 5 },
        z => z,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEN: f64 = 3000.0;

    /// Anda reto a 40 m/s, leva o empurrão (frente, esquerda, giro) em três quadros e continua.
    fn crash(d: &mut Damage, start: f64, (x, y, turn): (f64, f64, f64), warnings: u32) {
        let (mut v, mut north, mut w) = ((40.0, 0.0), 1.0, 0.0);
        for i in 0..60 {
            if (30..33).contains(&i) {
                v = (v.0 + x / 3.0, v.1 + y / 3.0);
                w += turn / 3.0;
            }
            north -= w / 60.0;
            v = (v.0 + w / 60.0 * v.1, v.1 - w / 60.0 * v.0);
            let time = start + i as f64 / 60.0;
            d.update(&Frame { time, pct: time * 40.0 / LEN % 1.0, vx: v.0, vy: v.1, north, warnings: if i > 32 { warnings } else { 0 }, ..Frame::default() }, LEN);
        }
    }
    fn hit(push: (f64, f64, f64)) -> Vec<usize> {
        let mut d = Damage::default();
        crash(&mut d, 0.0, push, OPTIONAL);
        (0..9).filter(|i| d.zones[*i] > 0.0).collect()
    }

    #[test]
    fn sabe_de_que_lado_veio() {
        assert_eq!(hit((-6.0, 0.0, 0.0)), [1], "de frente num muro, o carro é empurrado para trás");
        assert_eq!(hit((4.0, 0.0, 0.0)), [7], "por trás, para a frente");
        assert_eq!(hit((0.0, -3.0, 0.0)), [3], "do lado esquerdo, para a direita");
        assert_eq!(hit((0.0, 3.0, 0.0)), [5], "do lado direito, para a esquerda");
    }

    #[test]
    fn o_giro_diz_se_foi_na_ponta() {
        // braço de 1,8 m à frente: giro = braço x empurrão / SPIN; empurrado para a direita na frente, vira para a direita
        assert_eq!(hit((0.0, -3.0, -3.4)), [0], "roda dianteira esquerda");
        assert_eq!(hit((0.0, -3.0, 3.4)), [6], "traseira esquerda");
        assert_eq!(hit((0.0, 3.0, 3.4)), [2], "dianteira direita");
        assert_eq!(hit((-4.0, 0.0, 2.0)), [0], "muro só com a ponta esquerda da frente");
    }

    #[test]
    fn dirigir_nao_e_bater() {
        let (mut d, mut v, mut calm) = (Damage::default(), 60.0, 0.0f64);
        for i in 0..600 {
            // freada de 5 g que entra em um décimo de segundo, solta, e zebra sacudindo
            let brake = if i % 200 > 100 && v > 20.0 { -49.0 } else { 12.0 };
            calm += (brake - calm) / 6.0;
            v = (v + calm / 60.0).clamp(15.0, 70.0);
            let shake = if i % 50 < 10 { 0.12 * (i % 2) as f64 } else { 0.0 };
            d.update(&Frame { time: i as f64 / 60.0, pct: 0.5, vx: v + shake, vy: shake, ..Frame::default() }, LEN);
            assert!(!d.any(), "quadro {i}");
        }
    }

    #[test]
    fn guarda_ate_consertar_e_esquece_o_que_nao_quebrou() {
        let mut d = Damage::default();
        crash(&mut d, 0.0, (-6.0, 0.0, 0.0), REQUIRED);
        crash(&mut d, 1.0, (0.0, 0.0, 0.0), REQUIRED); // o quadro 0 vem sem aviso: consertou
        assert!(!d.any());
        crash(&mut d, 2.0, (4.0, 0.0, 0.0), OPTIONAL);
        assert!((3.0..5.0).contains(&d.zones[7]), "{:?}", d.zones);
        let still = |time, warnings| Frame { time, pct: 0.5, warnings, ..Frame::default() };
        d.update(&still(60.0, OPTIONAL), LEN);
        assert!(d.any(), "saiu e voltou para o carro: o jogo ainda pede o reparo");
        d.update(&still(60.01, 0), LEN);
        assert!(!d.any(), "consertado");
        crash(&mut d, 70.0, (4.0, 0.0, 0.0), 0);
        assert!(d.any(), "o toque aparece");
        d.update(&still(82.0, 0), LEN);
        assert!(!d.any(), "e some, porque não há nada para reparar");
        crash(&mut d, 90.0, (4.0, 0.0, 0.0), OPTIONAL);
        d.update(&still(1.0, 0), LEN);
        assert!(!d.any(), "sessão nova");
    }

    #[test]
    fn ser_levado_para_outro_lugar_nao_e_bater() {
        let mut d = Damage::default();
        for i in 0..60 {
            let (pct, vx) = if i < 30 { (0.2 + i as f64 * 0.0002, 60.0) } else { (0.7, 0.0) };
            d.update(&Frame { time: i as f64 / 60.0, pct, vx, ..Frame::default() }, LEN);
        }
        assert!(!d.any());
    }
}
