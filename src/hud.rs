//! Junta os cálculos no que a tela mostra.
use crate::logic::*;
use std::collections::VecDeque;

pub const TRACE: usize = 170; // quadros no gráfico dos pedais

#[derive(Default)]
pub struct Hud {
    radar_state: Radar,
    fuel_use: Fuel,
    delta_state: Delta,
    key: String,
    count: usize,
    // a cada quadro
    pub frame: Frame,
    pub shift: Option<Shift>,
    pub radar: RadarView,
    pub delta: Option<f64>,
    pub delta_label: &'static str,
    pub trace: VecDeque<(f32, f32)>,
    pub sectors: Sectors,
    pub sector_count: usize,
    // algumas vezes por segundo
    pub title: String,
    pub progress: String,
    pub race: bool,
    pub flag: Option<&'static Flag>,
    pub standings: Vec<Row>,
    pub relative: Vec<Row>,
    pub fuel_laps: Option<f64>,
    pub fuel_margin: Option<f64>,
}

impl Hud {
    pub fn update(&mut self, t: Frame, s: &Session) {
        if s.key != self.key {
            // outro carro ou outra pista: consumo, setores e volta de referência antigos não valem
            *self = Hud { key: s.key.clone(), ..Hud::default() };
        }
        self.fuel_use.update(&t);
        self.sectors.update(&t, s);
        self.delta_state.update(&t);
        self.shift = Some(shift(&t, s));
        self.radar = self.radar_state.update(&t, s);
        (self.delta, self.delta_label) = match (t.delta, self.delta_state.now()) {
            (Some(d), _) => (Some(d), "vs. sua melhor volta"),
            (_, Some(d)) => (Some(d), "vs. sua melhor volta de hoje"),
            _ => (None, "complete uma volta para comparar"),
        };
        self.trace.push_back((t.throttle as f32, t.brake as f32));
        if self.trace.len() > TRACE {
            self.trace.pop_front();
        }
        self.frame = t;
        if self.count.is_multiple_of(15) {
            self.slow(s);
        }
        self.count += 1;
    }

    fn slow(&mut self, s: &Session) {
        let t = &self.frame;
        let kind = s.types.get(&t.session_num).map_or("", |x| x);
        self.title = match kind {
            "Race" => "Corrida",
            "Practice" => "Treino",
            "Warmup" => "Aquecimento",
            "Offline Testing" => "Teste",
            k if k.contains("Qualify") => "Classificação",
            k => k,
        }
        .into();
        self.race = is_race(t, s);
        self.progress = if self.race && (1..32767).contains(&t.laps_total) {
            format!("Volta {} / {}", t.lap.max(1), t.laps_total)
        } else if t.time_remain < 604800.0 {
            clock(t.time_remain)
        } else {
            format!("Volta {}", t.lap)
        };
        self.flag = flag(t.flags);
        self.standings = standings(t, s);
        self.relative = relative(t, s);
        self.sector_count = s.sectors.len();
        let per_lap = self.fuel_use.per_lap();
        self.fuel_laps = per_lap.map(|p| t.fuel / p);
        self.fuel_margin = per_lap.zip(laps_to_go(t, s)).map(|(p, laps)| t.fuel - p * laps);
    }
}

// ---------- texto ----------
pub fn signed(n: f64, digits: usize) -> String {
    let text = format!("{:.digits$}", n.abs());
    let zero = text.bytes().all(|b| matches!(b, b'0' | b'.')); // "−0.0" não diz nada
    let sign = if zero { "" } else if n > 0.0 { "+" } else { "−" };
    format!("{sign}{text}")
}

pub fn lap_time(sec: f64) -> String {
    if sec.is_nan() || sec <= 0.0 {
        return "–".into();
    }
    let ms = (sec * 1000.0).round() as u64;
    format!("{}:{:02}.{:03}", ms / 60000, ms / 1000 % 60, ms % 1000)
}

pub fn clock(sec: f64) -> String {
    let s = sec.max(0.0) as u64;
    match s / 3600 {
        0 => format!("{}:{:02}", s / 60, s % 60),
        h => format!("{h}:{:02}:{:02}", s / 60 % 60, s % 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;

    #[test]
    fn textos() {
        assert_eq!([lap_time(94.9026), lap_time(59.9996), lap_time(-1.0)], ["1:34.903", "1:00.000", "–"]);
        assert_eq!([clock(65.9), clock(3725.0), clock(-3.0)], ["1:05", "1:02:05", "0:00"]);
        assert_eq!([signed(0.5, 2), signed(-1.25, 1), signed(-0.04, 1)], ["+0.50", "−1.2", "0.0"]);
    }

    // Dez minutos de corrida simulada pelo caminho inteiro.
    #[test]
    fn corrida_simulada() {
        let (mut hud, s, mut sides) = (Hud::default(), demo::session(), (0, 0));
        for i in 0..600 * 60 {
            let sec = i as f64 / 60.0;
            hud.update(demo::frame(sec), &s);
            let r = &hud.radar;
            sides = (sides.0 + r.left, sides.1 + r.right);
            assert!(r.left == 0 || r.cars.iter().any(|c| c.lane < 0), "aviso à esquerda sem carro em {sec} s");
            assert!(r.right == 0 || r.cars.iter().any(|c| c.lane > 0), "aviso à direita sem carro em {sec} s");
            assert!(r.cars.iter().all(|c| c.id != 5 || c.lane <= 0), "o carro da esquerda foi desenhado à direita em {sec} s");
        }
        assert!(sides.0 > 0 && sides.1 > 0);
        assert_eq!((hud.relative.len(), hud.standings.len(), hud.trace.len()), (7, 7, TRACE));
        assert!((hud.fuel_use.per_lap().unwrap() - 1.1).abs() < 0.02 && hud.fuel_margin.unwrap() > 0.0);
        assert_eq!((hud.title.as_str(), hud.progress.as_str()), ("Corrida", "Volta 12 / 15"));
    }

    // O caso da corrida em Oulton: o iRacing não tem volta guardada e nunca informa o delta.
    #[test]
    fn delta_funciona_sem_volta_guardada_no_iracing() {
        let (mut hud, s) = (Hud::default(), demo::session());
        let mut run = |from: f64, to: f64| {
            for i in (from * 60.0) as usize..(to * 60.0) as usize {
                hud.update(Frame { delta: None, ..demo::frame(i as f64 / 60.0) }, &s);
            }
            (hud.delta, hud.delta_label)
        };
        assert_eq!(run(0.0, 100.0), (None, "complete uma volta para comparar"));
        let (delta, label) = run(100.0, 200.0);
        assert_eq!(label, "vs. sua melhor volta de hoje");
        assert!(delta.unwrap().abs() < 0.05, "mesmo ritmo, delta zero");
    }
}
