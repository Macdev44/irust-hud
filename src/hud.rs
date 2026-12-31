//! Junta os cálculos no que a tela mostra.
use crate::{damage::Damage, demo, lang, logic::*, options, pit, replay::Replay, track::{self, Track}};
use std::{collections::VecDeque, path::PathBuf};

const MENU_S: f64 = 8.0; // quanto a lista do pit fica aberta depois da última tecla
pub const TRACE: usize = 170 * 3; // quadros guardados para o gráfico dos pedais

#[derive(Default)]
pub struct Hud {
    radar_state: Radar,
    fuel_use: Fuel,
    tape: Replay,
    delta_state: Delta,
    pub fastest: Fastest,
    key: String,
    pub count: usize, // quadros recebidos
    maps: Option<PathBuf>, // pasta dos mapas; None = não guarda
    pub preview: bool,     // corrida simulada: mostra até o que só apareceria no box
    // a cada quadro
    pub frame: Frame,
    pub shift: Option<Shift>,
    pub radar: RadarView,
    pub delta: Option<f64>,
    pub trace: VecDeque<(f32, f32)>,
    pub sectors: Sectors,
    pub sector_count: usize,
    pub map: Track,
    pub dots: Vec<Dot>,
    pub laps: Laps,
    pub incident_limit: i32,
    pub pit_limit: f64,
    pub box_m: f64, // metros até a minha vaga; negativo = já passou
    pub entry: Option<(f64, bool)>, // metros até o limite do pit, e se o lugar dele é certo
    pub row: usize, // linha escolhida na lista do pit
    menu_until: f64,
    pub damage: Damage,
    // algumas vezes por segundo
    pub kind: &'static str, // para as opções: "practice", "qualify", "race" ou nada, se o jogo não disse
    pub title: String,
    pub progress: String,
    pub race: bool,
    pub flag: Option<&'static Flag>,
    pub standings: Vec<Row>,
    pub relative: Vec<Row>,
    pub field: Option<f64>,
    pub left: (&'static str, String), // o que falta: "voltas restantes" ou "tempo restante"
    pub usage: [Option<f64>; 3],  // litros por volta: média, última, maior
    pub fuel_laps: Option<f64>,
    pub fuel_margin: Option<f64>,
}

impl Hud {
    pub fn new(maps: PathBuf) -> Self {
        Self { maps: Some(maps), ..Self::default() }
    }

    /// Para o Settings fora do carro: a corrida simulada já com algumas voltas dadas.
    pub fn demo(s: &Session) -> Self {
        let mut hud = Self { preview: true, ..Self::default() };
        (0..demo::START as usize * 10).for_each(|i| hud.update(demo::frame(i as f64 / 10.0), s));
        hud
    }

    /// Se há o que mostrar neste bloco. Em replay não vêm combustível nem spotter, e o delta espera uma volta inteira.
    pub fn has(&self, id: &str) -> bool {
        !self.frame.replay || match id {
            "radar" | "fuel" => false,
            "delta" => self.delta.is_some(),
            "damage" => self.damage.any(), // também não vem se o carro precisa de reparo: "sem danos" poderia ser mentira
            _ => true,
        }
    }

    /// Metros até o limite do pit, quando já estou perto o bastante para mostrar.
    pub fn near_pit(&self) -> Option<(f64, bool)> {
        self.entry.filter(|(m, _)| !self.frame.on_pit && *m < options::get("pit.near") as f64)
    }

    /// Se a lista do pit stop está na tela.
    pub fn menu(&self) -> bool {
        let asked = (self.frame.time..=self.frame.time + MENU_S).contains(&self.menu_until);
        options::on("pit.menu") && !self.frame.replay && (self.preview || self.frame.on_pit || self.near_pit().is_some() || asked)
    }

    /// Uma tecla da lista do pit: 0 sobe, 1 desce, 2 menos, 3 mais. Fechada, a primeira só abre. Devolve o que mandar ao jogo.
    pub fn menu_key(&mut self, key: usize) -> Vec<(u32, u32)> {
        let open = self.menu();
        self.menu_until = self.frame.time + MENU_S;
        let n = pit::ROWS.len();
        match key {
            _ if !open || self.frame.replay => return vec![],
            0 => self.row = (self.row + n - 1) % n,
            1 => self.row = (self.row + 1) % n,
            _ => return pit::change(self.row, key == 3, &self.frame.stop),
        }
        vec![]
    }

    pub fn update(&mut self, mut t: Frame, s: &Session) {
        let back = t.replay && (t.time < self.frame.time || t.session_num != self.frame.session_num);
        if s.key != self.key || t.replay != self.frame.replay || back {
            // outro carro, outra pista, ou o replay voltou: consumo, setores e volta de referência antigos não valem
            let maps = self.maps.take();
            let map = Track::of(maps.as_deref(), s);
            *self = Hud { key: s.key.clone(), maps, map, preview: self.preview, ..Hud::default() };
        }
        if t.replay {
            self.tape.fill(&mut t, s);
        }
        self.fuel_use.update(&t);
        self.sectors.update(&t, s);
        self.delta_state.update(&t);
        self.fastest.update(&t, s);
        self.laps.update(&t);
        if self.map.update(&t, s) && !t.replay && let Some(dir) = &self.maps {
            self.map.save(&track::file(dir, s));
        }
        if self.map.learn_entry(&self.frame, &t) && !t.replay && let Some(dir) = &self.maps {
            self.map.save_entry(dir, s);
        }
        self.entry = self.map.entry().map(|(at, sure)| ((at - t.pct).rem_euclid(1.0) * s.track_len, sure));
        self.damage.update(&t, s.track_len);
        self.dots = dots(&t, s);
        self.box_m = wrap(s.box_pct - t.pct) * s.track_len;
        self.shift = Some(shift(&t, s));
        self.radar = self.radar_state.update(&t, s);
        self.delta = match options::get("delta.versus") {
            0.0 => t.delta.or(self.delta_state.now(false)), // o do iRacing só existe quando ele tem uma volta guardada
            v => self.delta_state.now(v == 2.0),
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
        let (t, w) = (&self.frame, lang::t());
        let kind = s.types.get(&t.session_num).map_or("", |x| x);
        self.title = match kind {
            "Race" => w.sessions[0],
            "Practice" => w.sessions[1],
            "Warmup" => w.sessions[2],
            "Offline Testing" => w.sessions[3],
            k if k.contains("Qualify") => w.sessions[4],
            k => k,
        }
        .into();
        self.race = is_race(t, s);
        self.kind = match kind {
            "" => "",
            "Race" => "race",
            k if k.contains("Qualify") => "qualify",
            _ => "practice",
        };
        let to_go = laps_to_go(t, s);
        let by_laps = self.race && (1..32767).contains(&t.laps_total); // muita corrida por voltas também tem um tempo máximo
        let by_time = (0.0..604800.0).contains(&t.time_remain); // antes da largada vem -1
        self.left = match to_go {
            Some(n) if by_laps => (w.laps_left, format!("{:.0}", n.ceil())),
            _ if by_time => (w.time_left, clock(t.time_remain)),
            _ => (w.time_left, "–".into()),
        };
        self.progress = if by_laps {
            format!("{} {}/{}", w.lap, t.lap.clamp(1, t.laps_total), t.laps_total)
        } else if by_time {
            clock(t.time_remain)
        } else {
            format!("{} {}", w.lap, t.lap)
        };
        self.flag = flag(t.flags);
        self.standings = standings(t, s, options::get("standings.shown") as usize, options::on("standings.leader"));
        self.relative = relative(t, s, options::get("relative.side") as usize, options::on("relative.pit"));
        self.sector_count = s.sectors.len();
        (self.incident_limit, self.pit_limit) = (s.incident_limit, s.pit_limit);
        self.field = field_strength(t, s);
        let per_lap = self.fuel_use.per_lap();
        self.usage = [per_lap, self.fuel_use.last(), self.fuel_use.most()];
        self.fuel_laps = per_lap.map(|p| t.fuel / p);
        self.fuel_margin = per_lap.zip(to_go).map(|(p, laps)| t.fuel - p * (laps + options::get("fuel.margin") as f64));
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

    #[test]
    fn textos() {
        assert_eq!([lap_time(94.9026), lap_time(59.9996), lap_time(-1.0)], ["1:34.903", "1:00.000", "–"]);
        assert_eq!([clock(65.9), clock(3725.0), clock(-3.0)], ["1:05", "1:02:05", "0:00"]);
        assert_eq!([signed(0.5, 2), signed(-1.25, 1), signed(-0.04, 1)], ["+0.50", "−1.2", "0.0"]);
    }

    #[test]
    fn corrida_com_voltas_e_tempo_maximo_conta_voltas() {
        let (s, base) = (demo::session(), demo::frame(0.0)); // volta 6 de 15
        let left = |laps_total, time_remain| {
            let mut hud = Hud::default();
            hud.update(Frame { laps_total, time_remain, ..base.clone() }, &s);
            (hud.left.0 == lang::t().laps_left, hud.left.1, hud.progress)
        };
        assert_eq!(left(15, 1200.0), (true, "10".into(), "Lap 6/15".into()));
        assert_eq!(left(15, 604800.0), (true, "10".into(), "Lap 6/15".into()));
        assert_eq!(left(5, 604800.0), (true, "0".into(), "Lap 5/5".into()), "depois da bandeirada");
        assert_eq!(left(15, 200.0).1, "3", "o tempo acaba antes das voltas");
        assert_eq!(left(32767, 1200.0), (false, "20:00".into(), "20:00".into()));
        assert_eq!(left(32767, -1.0), (false, "–".into(), "Lap 6".into()));
    }

    // O programa passa horas na bandeja: a prévia do Settings não pode mostrar volta 40 de 15 nem tanque negativo.
    #[test]
    fn previa_vale_a_qualquer_hora() {
        let s = demo::session();
        let mut hud = Hud::demo(&s);
        for i in 0..3 * 3600 * 10 {
            hud.update(demo::frame(demo::clock(i as f64 / 10.0)), &s);
            let t = &hud.frame;
            assert!(t.fuel > 0.0 && t.lap <= t.laps_total && t.incidents < s.incident_limit, "em {i}: {} L, volta {}, {}x", t.fuel, t.lap, t.incidents);
            assert!(hud.laps.list.iter().all(|l| l.number < t.lap), "volta que ainda não aconteceu em {i}");
        }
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
        assert!(!hud.map.shape.is_empty() && hud.dots.len() == 14 && hud.dots[13].me);
        assert_eq!(hud.laps.list.iter().map(|l| l.number).collect::<Vec<_>>(), [11, 10, 9, 8, 7, 6]);
        assert_eq!((hud.kind, hud.standings[0].pos), ("race", 1));
        assert!((hud.fuel_use.per_lap().unwrap() - 1.1).abs() < 0.02 && hud.fuel_margin.unwrap() > 0.0);
        assert_eq!((hud.title.as_str(), hud.progress.as_str()), ("Race", "Lap 12/15"));
    }

    #[test]
    fn a_lista_do_pit_abre_perto_do_box_ou_com_uma_tecla() {
        let s = demo::session();
        let mut hud = Hud::default();
        let at = |time, pct, on_pit| Frame { time, pct, on_pit, stop: Stop::default(), ..demo::frame(demo::START) };
        hud.update(at(100.0, 0.3, false), &s);
        assert!(!hud.menu(), "longe do box");
        assert!(hud.menu_key(3).is_empty() && hud.menu(), "a primeira tecla só abre");
        assert_eq!((hud.menu_key(3), hud.row), (vec![(2, 1)], 0));
        assert!(hud.menu_key(0).is_empty() && hud.row == 3, "de cima, dá a volta");
        hud.update(at(108.5, 0.3, false), &s);
        assert!(!hud.menu(), "fecha sozinha");
        hud.update(at(109.0, 0.3, true), &s);
        assert!(hud.menu(), "no box fica aberta");
        let entry = hud.map.entry().unwrap().0;
        hud.update(at(110.0, entry - 400.0 / s.track_len, false), &s);
        assert!(hud.menu() && hud.near_pit().is_some_and(|(m, _)| (m - 400.0).abs() < 1.0));
        hud.update(at(111.0, entry - 600.0 / s.track_len, false), &s);
        assert!(hud.near_pit().is_none());
        hud.update(Frame { replay: true, ..at(112.0, 0.3, true) }, &s);
        assert!(!hud.menu() && hud.menu_key(3).is_empty(), "replay não manda nada");
    }

    #[test]
    fn mapa_fica_guardado_para_a_proxima_sessao() {
        let (dir, s) = (std::env::temp_dir().join("irust-teste-hud"), Session { key: "demo".into(), ..demo::session() });
        let mut hud = Hud::new(dir.clone());
        (0..200 * 60).for_each(|i| hud.update(demo::frame(i as f64 / 60.0), &s));
        assert!(!hud.map.shape.is_empty());
        let mut again = Hud::new(dir.clone());
        again.update(demo::frame(0.0), &s);
        assert!(!again.map.shape.is_empty(), "sem dar volta nenhuma");
        std::fs::remove_dir_all(dir).unwrap();
    }

    // O caso da corrida em Oulton: o iRacing não tem volta guardada e nunca informa o delta.
    #[test]
    fn delta_funciona_sem_volta_guardada_no_iracing() {
        let (mut hud, s) = (Hud::default(), demo::session());
        let mut run = |from: f64, to: f64| {
            for i in (from * 60.0) as usize..(to * 60.0) as usize {
                hud.update(Frame { delta: None, ..demo::frame(i as f64 / 60.0) }, &s);
            }
            hud.delta
        };
        assert_eq!(run(0.0, 100.0), None);
        assert!(run(100.0, 200.0).unwrap().abs() < 0.05, "mesmo ritmo, delta zero");
    }
}
