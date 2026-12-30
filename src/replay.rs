//! Em replay o iRacing deixa de mandar parte da telemetria: tempos de volta, tempo estimado de cada carro, combustível e spotter.
//! Os tempos dá para refazer com o que ele ainda manda; combustível e spotter não, e os blocos deles saem da tela.
use crate::logic::{Frame, Session, est_lap, wrap};
use std::collections::HashMap;

const MARKS: usize = 1024; // pontos da volta em que se anota a hora em que cada carro passou

#[derive(Default)]
pub struct Replay {
    cars: HashMap<usize, (f64, Vec<f64>)>, // carro -> (onde estava, hora em que passou em cada ponto; NaN = não vi)
    time: f64,
}

impl Replay {
    pub fn fill(&mut self, t: &mut Frame, s: &Session) {
        let dt = t.time - self.time;
        if !(0.0..2.0).contains(&dt) {
            self.cars.clear(); // o replay pulou
        }
        for (id, c) in t.cars.iter().enumerate().filter(|(_, c)| c.in_world) {
            let (at, times) = self.cars.entry(id).or_insert_with(|| (c.pct, vec![f64::NAN; MARKS]));
            let step = wrap(c.pct - *at);
            if !(-0.001..=0.05).contains(&step) {
                times.fill(f64::NAN); // guincho
            }
            let (from, to) = (*at * MARKS as f64, (*at + step) * MARKS as f64);
            for k in from.floor() as usize + 1..=to.floor() as usize {
                times[k % MARKS] = self.time + dt * (k as f64 - from) / (to - from);
            }
            *at = c.pct;
        }
        self.time = t.time;

        let Some(me) = t.cars.get(t.me) else { return };
        let (mine, lap) = (me.pct, est_lap(t, s));
        (t.last, t.best) = (me.last, me.best);
        t.current = self.cars.get(&t.me).map(|c| t.time - c.1[0]).filter(|x| !x.is_nan()).unwrap_or(0.0);
        for id in 0..t.cars.len() {
            // A diferença é há quanto tempo o da frente passou por onde o de trás está. Enquanto não vi, vale a distância.
            let (pct, d) = (t.cars[id].pct, wrap(t.cars[id].pct - mine));
            let ago = if d > 0.0 { self.since(id, mine) } else { self.since(t.me, pct).map(|x| -x) };
            t.cars[id].est = if id == t.me { 0.0 } else { ago.unwrap_or(d * lap) };
        }
    }

    /// Há quanto tempo o carro passou neste ponto da volta.
    fn since(&self, id: usize, pct: f64) -> Option<f64> {
        let (at, times) = (pct.max(0.0) * MARKS as f64, &self.cars.get(&id)?.1);
        let (a, b) = (times[at as usize % MARKS], times[(at as usize + 1) % MARKS]);
        (b >= a).then(|| self.time - a - (b - a) * at.fract()) // NaN, ou b ainda da volta anterior: não dá
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{demo, hud::Hud, logic::CarFrame, options};

    /// O que chega em replay: o mesmo quadro sem o que o iRacing não manda.
    fn seen(sec: f64) -> Frame {
        let f = demo::frame(sec);
        let mut cars: Vec<_> = f.cars.iter().map(|c| CarFrame { est: 0.0, ..c.clone() }).collect();
        (cars[f.me].last, cars[f.me].best) = (f.last, f.best);
        Frame { replay: true, current: 0.0, last: 0.0, best: 0.0, delta: None, fuel: 0.0, fuel_pct: 0.0, spotter: 0, warnings: 0, cars, ..f }
    }
    fn session() -> Session {
        let mut s = demo::session();
        s.est_lap = 0.0;
        s.cars.values_mut().for_each(|c| c.est = 0.0);
        s
    }

    #[test]
    fn refaz_os_tempos_que_faltam() {
        let (mut hud, mut live, s, full) = (Hud::default(), Hud::default(), session(), demo::session());
        (0..200 * 60).for_each(|i| hud.update(seen(i as f64 / 60.0), &s));
        (0..200 * 60).for_each(|i| live.update(demo::frame(i as f64 / 60.0), &full));
        assert_eq!(hud.relative.iter().map(|r| (r.id, r.laps)).collect::<Vec<_>>(), live.relative.iter().map(|r| (r.id, r.laps)).collect::<Vec<_>>());
        for (a, b) in hud.relative.iter().zip(&live.relative).chain(hud.standings.iter().zip(&live.standings)) {
            assert!(a.gap.zip(b.gap).map_or(a.me, |(a, b)| (a - b).abs() < 0.3), "{}: {:?} e ao vivo {:?}", a.name, a.gap, b.gap);
        }
        let (f, me) = (&hud.frame, demo::frame(200.0 - 1.0 / 60.0));
        assert!((f.current - me.current).abs() < 0.05 && (f.last, f.best) == (me.last, me.best));
        assert!(hud.delta.unwrap().abs() < 0.05, "a volta de referência é a que passou no replay");
    }

    // A diferença é a da hora em que se passa no mesmo ponto, mesmo onde um está mais devagar que o outro.
    #[test]
    fn diferenca_em_curva_lenta() {
        let at = |x: f64| if x < 10.0 { x / 200.0 } else { 0.05 + (x - 10.0) / 1000.0 }; // freia forte em 0,05
        let (mut tape, s) = (Replay::default(), Session { track_len: 4000.0, ..Session::default() });
        let mut run = |time: f64| {
            let cars = [time, time - 2.0].map(|x| CarFrame { pct: at(x.max(0.0)), in_world: true, ..CarFrame::default() }).to_vec();
            let mut t = Frame { me: 1, time, cars, ..Frame::default() };
            tape.fill(&mut t, &s);
            t.cars[0].est
        };
        let gaps: Vec<f64> = (0..15 * 60).map(|i| run(i as f64 / 60.0)).collect();
        assert!(gaps[4 * 60..].iter().all(|g| (g - 2.0).abs() < 0.15), "pela distância, na freada ela cairia para 0,2");
    }

    #[test]
    fn voltar_o_replay_ou_sair_dele_recomeca() {
        let (dir, s) = (std::env::temp_dir().join("irust-teste-replay"), Session { key: "demo".into(), ..session() }); // pista sem mapa pronto
        let mut hud = Hud::new(dir.clone());
        (0..250 * 60).for_each(|i| hud.update(seen(i as f64 / 60.0), &s));
        assert!(hud.delta.is_some() && !hud.laps.list.is_empty() && hud.usage == [None; 3]);
        assert!(!hud.map.shape.is_empty() && !dir.exists(), "o mapa serve para agora, e nada vai para o disco");
        hud.update(seen(100.0), &s);
        assert!(hud.delta.is_none() && hud.laps.list.is_empty() && hud.frame.current == 0.0, "o que vem depois ainda não aconteceu");
        (100 * 60..300 * 60).for_each(|i| hud.update(seen(i as f64 / 60.0), &s));
        assert!(hud.delta.is_some());
        hud.update(Frame { delta: None, ..demo::frame(300.0) }, &s);
        assert!(hud.delta.is_none() && hud.laps.list.is_empty(), "ao vivo não se compara com o replay");
    }

    #[test]
    fn some_so_o_que_nao_tem_dado() {
        options::load("");
        let (s, ids) = (session(), ["radar", "fuel", "delta", "times", "cluster"]);
        let mut hud = Hud::default();
        hud.update(demo::frame(0.0), &s);
        assert_eq!(ids.map(|id| hud.has(id)), [true; 5]);
        hud.update(seen(1.0), &s);
        assert_eq!(ids.map(|id| hud.has(id)), [false, false, false, true, true]);
    }
}
