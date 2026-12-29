//! Cálculos do HUD, sem Windows nem iRacing: recebem um quadro de telemetria e os dados da sessão.
use std::collections::{BTreeMap, HashMap};

pub const CAR_M: f64 = 4.6; // comprimento típico de um carro, em metros
pub const RADAR_M: f64 = 20.0; // alcance do radar para a frente e para trás
const ALONGSIDE_M: f64 = 8.0; // até onde um carro pode ser o que o spotter está avisando
const HOLD_S: f64 = 3.0; // por quanto tempo o lado continua valendo depois que o spotter se cala
const UNLIMITED_LAPS: i32 = 32767;
const UNLIMITED_TIME: f64 = 604800.0;

#[derive(Clone, Default)]
pub struct CarFrame {
    pub pct: f64,
    pub lap: i32,
    pub est: f64,
    pub in_world: bool,
    pub pit: bool,
    pub pos: i32,
    pub last: f64,
    pub best: f64,
}

/// Um quadro da telemetria. Os nomes do iRacing estão em telemetry.rs.
#[derive(Clone, Default)]
pub struct Frame {
    pub me: usize,
    pub session_num: i32,
    pub session_state: i32,
    pub time: f64,
    pub time_remain: f64,
    pub time_total: f64,
    pub laps_total: i32,
    pub flags: u32,
    pub on_track: bool,
    pub on_pit: bool,
    pub lap: i32,
    pub pct: f64,
    pub current: f64,
    pub last: f64,
    pub best: f64,
    pub delta: Option<f64>,
    pub gear: i32,
    pub speed: f64,
    pub rpm: f64,
    pub throttle: f64,
    pub brake: f64,
    pub fuel: f64,
    pub spotter: i32,
    pub dist_ahead: f64,
    pub dist_behind: f64,
    pub lights: Rpm,
    pub cars: Vec<CarFrame>,
}

#[derive(Clone, Copy, Default)]
pub struct Rpm {
    pub first: f64,
    pub last: f64,
    pub blink: f64,
}

#[derive(Clone, Default)]
pub struct Car {
    pub name: String,
    pub ir: i32,
    pub class: i32,
    pub est: f64,
}

#[derive(Clone, Default)]
pub struct Session {
    pub key: String,
    pub track_len: f64,
    pub est_lap: f64,
    pub lights: Rpm,
    pub redline: f64,
    pub sectors: Vec<f64>,
    pub cars: BTreeMap<usize, Car>,
    pub grid: BTreeMap<usize, i32>,
    pub types: BTreeMap<i32, String>,
}

/// Diferença entre duas posições na volta, em [-0,5; 0,5]: resolve a linha de chegada.
fn wrap(d: f64) -> f64 {
    d - d.round()
}

pub fn is_race(t: &Frame, s: &Session) -> bool {
    s.types.get(&t.session_num).is_some_and(|x| x == "Race")
}

/// Carros da sessão que têm telemetria neste quadro.
fn cars<'a>(t: &'a Frame, s: &'a Session) -> impl Iterator<Item = (usize, &'a Car, &'a CarFrame)> {
    s.cars.iter().filter_map(|(&id, c)| Some((id, c, t.cars.get(id)?)))
}

// ---------- dados da sessão ----------
fn short_name(full: &str) -> String {
    let parts: Vec<&str> = full.split_whitespace().collect();
    match parts[..] {
        [] => String::new(),
        [one] => one.into(),
        [first, .., last] => format!("{}. {last}", first.chars().next().unwrap()),
    }
}

type Item<'a> = HashMap<&'a str, &'a str>;

/// Leitor só do formato do iRacing. Um leitor de YAML comum rejeita nomes de piloto com ":" ou "@".
struct Section<'a>(Vec<&'a str>);
impl<'a> Section<'a> {
    fn new(text: &'a str, name: &str) -> Self {
        let mut lines = text.lines().skip_while(|l| l.trim_end().strip_suffix(':') != Some(name));
        lines.next();
        Self(lines.take_while(|l| l.starts_with(' ') || l.trim().is_empty()).collect())
    }
    fn pair(line: &'a str) -> Option<(&'a str, &'a str)> {
        let (k, v) = line.split_once(':')?;
        let v = v.trim();
        Some((k.trim(), v.strip_prefix('"').and_then(|v| v.strip_suffix('"')).unwrap_or(v)))
    }
    fn get(&self, key: &str) -> &'a str {
        self.0.iter().filter(|l| !l.starts_with("  ")).filter_map(|l| Self::pair(l)).find(|(k, _)| *k == key).map_or("", |x| x.1)
    }
    /// Itens " - Chave: valor"; listas dentro deles (mais recuadas) são ignoradas.
    fn list(&self, name: &str) -> Vec<Item<'a>> {
        let mut out: Vec<Item> = vec![];
        let body = self.0.iter().skip_while(|l| l.trim_end().strip_prefix(' ').and_then(|l| l.strip_suffix(':')) != Some(name));
        let mut body = body.skip(1).peekable();
        let pad = body.peek().map_or(0, |l| l.len() - l.trim_start().len()); // o recuo da lista é o do primeiro item
        for line in body {
            let Some(line) = line.get(pad..).filter(|_| line[..pad].trim().is_empty()) else { break };
            let (first, rest) = match (line.strip_prefix("- "), line.strip_prefix("  ")) {
                (Some(rest), _) => (true, rest),
                (_, Some(rest)) => (false, rest),
                _ => break,
            };
            if first {
                out.push(Item::new());
            }
            if !rest.starts_with([' ', '-']) && let (Some(item), Some((k, v))) = (out.last_mut(), Self::pair(rest)) {
                item.insert(k, v);
            }
        }
        out
    }
}

/// O número no começo do texto: "3.70 km" vira 3,7. Zero quando não há.
fn num(text: &str) -> f64 {
    text.split_whitespace().next().and_then(|x| x.parse().ok()).unwrap_or(0.0)
}

pub fn parse_session(text: &str) -> Option<Session> {
    let int = |item: &Item, key: &str| num(item.get(key).unwrap_or(&"")) as i32;
    let float = |item: &Item, key: &str| num(item.get(key).unwrap_or(&""));
    let text_of = |item: &Item, key: &str| item.get(key).unwrap_or(&"").to_string();
    let (weekend, driver) = (Section::new(text, "WeekendInfo"), Section::new(text, "DriverInfo"));
    let drivers = driver.list("Drivers");
    let me = num(driver.get("DriverCarIdx")) as i32;
    let car = drivers.iter().find(|d| int(d, "CarIdx") == me).map(|d| text_of(d, "CarPath")).unwrap_or_default();
    let s = Session {
        key: format!("{}|{car}", weekend.get("TrackID")),
        track_len: num(weekend.get("TrackLength")) * 1000.0,
        est_lap: num(driver.get("DriverCarEstLapTime")),
        lights: Rpm {
            first: num(driver.get("DriverCarSLFirstRPM")),
            last: num(driver.get("DriverCarSLLastRPM")),
            blink: num(driver.get("DriverCarSLBlinkRPM")),
        },
        redline: num(driver.get("DriverCarRedLine")),
        sectors: Section::new(text, "SplitTimeInfo").list("Sectors").iter().map(|x| float(x, "SectorStartPct")).collect(),
        cars: drivers
            .iter()
            .filter(|d| int(d, "CarIsPaceCar") == 0 && int(d, "IsSpectator") == 0)
            .map(|d| {
                let car = Car { name: short_name(&text_of(d, "UserName")), ir: int(d, "IRating"), class: int(d, "CarClassID"), est: float(d, "CarClassEstLapTime") };
                (int(d, "CarIdx") as usize, car)
            })
            .collect(),
        grid: Section::new(text, "QualifyResultsInfo").list("Results").iter().map(|r| (int(r, "CarIdx") as usize, int(r, "ClassPosition") + 1)).collect(),
        types: Section::new(text, "SessionInfo").list("Sessions").iter().map(|x| (int(x, "SessionNum"), text_of(x, "SessionType"))).collect(),
    };
    (s.track_len > 0.0 && !s.cars.is_empty()).then_some(s)
}

// ---------- radar ----------
/// O iRacing não informa a posição lateral dos outros carros. O que existe é a distância ao longo da pista e o
/// aviso do spotter (esquerda/direita). Quem o spotter não apontou fica sem lado, e a tela mostra só a distância.
#[derive(Default)]
pub struct Radar {
    sides: HashMap<usize, (i32, f64)>, // carro -> (faixa, até quando vale)
}

#[derive(Clone, Debug, PartialEq)]
pub struct RadarCar {
    pub id: usize,
    pub d: f64,    // metros; positivo = à frente
    pub lane: i32, // -2, -1, 1, 2; 0 = lado desconhecido
}

#[derive(Default)]
pub struct RadarView {
    pub left: usize,
    pub right: usize,
    pub cars: Vec<RadarCar>,
}

impl Radar {
    pub fn update(&mut self, t: &Frame, s: &Session) -> RadarView {
        let (left, right) = match t.spotter {
            2 => (1, 0),
            3 => (0, 1),
            4 => (1, 1),
            5 => (2, 0),
            6 => (0, 2),
            _ => (0, 0),
        };
        let mine = t.cars.get(t.me).map_or(t.pct, |c| c.pct);
        // Prazo longe demais: o relógio voltou, é outra sessão.
        self.sides.retain(|_, (_, until)| (t.time..=t.time + HOLD_S).contains(until));
        let mut list: Vec<RadarCar> = cars(t, s)
            .filter(|(id, _, c)| *id != t.me && c.in_world && c.pit == t.on_pit)
            .map(|(id, _, c)| RadarCar { id, d: wrap(c.pct - mine) * s.track_len, lane: self.sides.get(&id).map_or(0, |x| x.0) })
            .filter(|c| c.d.abs() <= RADAR_M)
            .collect();

        let mut near: Vec<&mut RadarCar> = list.iter_mut().filter(|c| c.d.abs() < ALONGSIDE_M).collect();
        for (i, lane) in assign(&near, left, right) {
            near[i].lane = lane;
            self.sides.insert(near[i].id, (lane, t.time + HOLD_S));
        }
        // Emparelhado sem aviso do spotter: está longe para o lado, e não há como dizer qual.
        list.retain(|c| c.lane != 0 || c.d.abs() >= CAR_M);
        RadarView { left, right, cars: list }
    }
}

/// Quais dos carros próximos são os que o spotter está avisando, e em que faixa.
fn assign(near: &[&mut RadarCar], left: usize, right: usize) -> Vec<(usize, i32)> {
    // Perto é barato, trocar de lado é caro.
    let cost = |i: usize, side: i32| {
        let c = &near[i];
        c.d.abs() + if c.lane * side < 0 { 10.0 } else if c.lane * side > 0 { -1.5 } else { 0.0 }
    };
    let n = near.len();
    if left > 0 && right > 0 {
        let pairs = (0..n).flat_map(|a| (0..n).map(move |b| (a, b))).filter(|(a, b)| a != b);
        return match pairs.min_by(|x, y| (cost(x.0, -1) + cost(x.1, 1)).total_cmp(&(cost(y.0, -1) + cost(y.1, 1)))) {
            Some((a, b)) => vec![(a, -1), (b, 1)],
            None if n == 1 => vec![(0, if near[0].lane > 0 { 1 } else { -1 })],
            None => vec![],
        };
    }
    let side = if left > 0 { -1 } else { 1 };
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| cost(a, side).total_cmp(&cost(b, side)));
    order.truncate(left + right);
    order.sort_by_key(|&i| if near[i].lane == 0 { 9 } else { near[i].lane.abs() });
    order.into_iter().zip(1..).map(|(i, k)| (i, side * k)).collect()
}

// ---------- gaps ----------
struct Gap {
    dp: f64,    // fração de volta até o carro; positivo = à frente
    total: f64, // idem, contando voltas inteiras
    time: f64,
    laps: i32,
    lap_time: f64,
}

fn gap_to(t: &Frame, s: &Session, car: &Car, c: &CarFrame) -> Gap {
    let me = t.cars.get(t.me).cloned().unwrap_or_default();
    let lap = s.cars.get(&t.me).map(|c| c.est).filter(|e| *e > 0.0).unwrap_or(s.est_lap).max(1.0);
    let dp = wrap(c.pct - me.pct);
    let total = (c.lap - me.lap) as f64 + c.pct - me.pct;
    // O tempo estimado de cada classe usa a volta daquela classe; converte para a minha.
    let mut time = c.est * lap / if car.est > 0.0 { car.est } else { lap } - me.est;
    time -= ((time - dp * lap) / lap).round() * lap;
    Gap { dp, total, time, laps: (total - dp).round() as i32, lap_time: lap }
}

#[derive(Default)]
pub struct Row {
    pub me: bool,
    pub pos: i32,
    pub name: String,
    pub ir: i32,
    pub gain: Option<i32>,
    pub gap: Option<f64>,
    pub laps: i32,
    pub time: f64,
    pub pit: bool,
}

pub fn relative(t: &Frame, s: &Session) -> Vec<Row> {
    let race = is_race(t, s);
    let mut rows: Vec<(f64, Row)> = cars(t, s)
        .filter(|(id, _, c)| *id == t.me || c.in_world)
        .map(|(id, car, c)| {
            let (g, me) = (gap_to(t, s, car, c), id == t.me);
            let row = Row {
                me, pos: c.pos, name: car.name.clone(), ir: car.ir, pit: c.pit,
                gap: Some(if me { 0.0 } else { g.time }), laps: if race { g.laps } else { 0 }, ..Row::default()
            };
            (if me { 0.0 } else { g.dp }, row)
        })
        .collect();
    rows.sort_by(|a, b| b.0.total_cmp(&a.0));
    let Some(i) = rows.iter().position(|r| r.1.me) else { return vec![] };
    rows.into_iter().map(|r| r.1).skip(i.saturating_sub(3)).take(i.min(3) + 4).collect()
}

pub fn standings(t: &Frame, s: &Session) -> Vec<Row> {
    let (race, class) = (is_race(t, s), s.cars.get(&t.me).map(|c| c.class));
    let mut all: Vec<Row> = vec![];
    for (id, car, c) in cars(t, s) {
        let grid = s.grid.get(&id).copied().filter(|_| race);
        // Antes da largada o iRacing ainda não dá posição; vale o grid.
        let pos = if c.pos > 0 { c.pos } else { grid.unwrap_or(0) };
        if Some(car.class) != class || (pos == 0 && id != t.me) {
            continue;
        }
        let mut row = Row {
            me: id == t.me, pos, name: car.name.clone(), pit: c.pit, time: if race { c.last } else { c.best },
            gain: grid.filter(|_| pos > 0).map(|g| g - pos), ..Row::default()
        };
        if race && !row.me && c.in_world {
            let g = gap_to(t, s, car, c);
            row.laps = g.total.trunc() as i32;
            row.gap = Some(g.time + g.laps as f64 * g.lap_time);
        }
        all.push(row);
    }
    all.sort_by_key(|r| if r.pos > 0 { r.pos } else { 999 });
    if !race && let Some(lead) = all.first().map(|r| r.time).filter(|x| *x > 0.0) {
        for r in all.iter_mut().filter(|r| r.time > 0.0) {
            r.gap = Some(r.time - lead);
        }
    }
    // Líder sempre, mais uma janela de 6 com dois à minha frente.
    let me = all.iter().position(|r| r.me).unwrap_or(0) as isize;
    let start = (me - 2).min(all.len() as isize - 6).max(1) as usize;
    all.into_iter().enumerate().filter(|(i, _)| *i == 0 || (start..start + 6).contains(i)).map(|x| x.1).collect()
}

// ---------- combustível ----------
#[derive(Default)]
pub struct Fuel {
    laps: Vec<f64>,
    lap: Option<i32>,
    start: Option<f64>,
    level: Option<f64>,
}

impl Fuel {
    pub fn per_lap(&self) -> Option<f64> {
        (!self.laps.is_empty()).then(|| self.laps.iter().sum::<f64>() / self.laps.len() as f64)
    }

    pub fn update(&mut self, t: &Frame) {
        if !t.on_track {
            (self.lap, self.start, self.level) = (None, None, None);
            return;
        }
        // Box ou reabastecimento estraga a conta desta volta.
        if t.on_pit || self.level.is_some_and(|l| t.fuel > l + 0.3) {
            self.start = None;
        }
        if self.lap != Some(t.lap) {
            if let Some(start) = self.start && self.lap == Some(t.lap - 1) && start > t.fuel {
                self.laps.push(start - t.fuel);
                if self.laps.len() > 5 {
                    self.laps.remove(0);
                }
            }
            self.start = (self.lap.is_some() && !t.on_pit).then_some(t.fuel);
            self.lap = Some(t.lap);
        }
        self.level = Some(t.fuel);
    }
}

/// Estimativa de voltas até a bandeirada, contando o resto da atual. None = fora de corrida ou sem limite.
pub fn laps_to_go(t: &Frame, s: &Session) -> Option<f64> {
    if !is_race(t, s) {
        return None;
    }
    let pct = if t.lap > 0 { t.pct } else { 0.0 };
    let mut left = f64::INFINITY;
    if t.laps_total > 0 && t.laps_total < UNLIMITED_LAPS {
        left = (t.laps_total - (t.lap - 1).max(0)) as f64 - pct;
    }
    let time = if t.session_state < 4 { t.time_total } else { t.time_remain };
    let lap = if t.best > 0.0 { t.best } else { s.est_lap };
    if (0.0..UNLIMITED_TIME).contains(&time) && lap > 0.0 {
        left = left.min((pct + time / lap).ceil() - pct);
    }
    left.is_finite().then_some(left.max(0.0))
}

// ---------- setores e delta ----------
/// Quanto avancei desde o quadro anterior. None em teleporte, ré ou troca de sessão: o que estava sendo medido não vale.
fn advance(prev: Option<(f64, f64)>, t: &Frame) -> Option<f64> {
    let (pct, time) = prev?;
    let step = wrap(t.pct - pct);
    (t.on_track && t.time >= time && (-0.001..=0.05).contains(&step)).then_some(step)
}

#[derive(Clone, Copy)]
pub struct Split {
    pub time: f64,
    pub diff: Option<f64>,
}

#[derive(Default)]
pub struct Sectors {
    best: HashMap<usize, f64>,
    pub last: HashMap<usize, Split>,
    pub idx: usize,
    prev: Option<(f64, f64)>,
    t0: Option<f64>,
}

impl Sectors {
    pub fn update(&mut self, t: &Frame, s: &Session) {
        let n = s.sectors.len();
        if n < 2 {
            return;
        }
        let idx = s.sectors.iter().rposition(|x| *x <= t.pct).unwrap_or(0);
        match (advance(self.prev, t), self.prev) {
            (Some(step), Some((pct, time))) if idx != self.idx => {
                let into = if step > 0.0 { (wrap(s.sectors[idx] - pct) / step).clamp(0.0, 1.0) } else { 0.0 };
                let crossed = time + (t.time - time) * into;
                if let Some(t0) = self.t0 && idx == (self.idx + 1) % n {
                    let (done, took) = (self.idx, crossed - t0);
                    let best = self.best.get(&done).copied();
                    if done == 0 {
                        self.last.clear();
                    }
                    self.last.insert(done, Split { time: took, diff: best.map(|b| took - b) });
                    self.best.insert(done, best.unwrap_or(took).min(took));
                }
                self.t0 = Some(crossed);
            }
            (None, _) => self.t0 = None,
            _ => {}
        }
        self.idx = idx;
        self.prev = Some((t.pct, t.time));
    }
}

/// Compara a volta atual com a melhor volta completa que o HUD viu, ponto a ponto da pista.
/// O delta do iRacing só existe quando ele tem uma volta válida guardada para o carro e a pista.
#[derive(Default)]
pub struct Delta {
    best: Vec<(f64, f64)>, // (ponto da volta, tempo desde a linha); o último é (1, tempo da volta)
    lap: Vec<(f64, f64)>,
    start: Option<f64>,
    prev: Option<(f64, f64)>,
}

impl Delta {
    pub fn update(&mut self, t: &Frame) {
        match (advance(self.prev, t).filter(|_| !t.on_pit), self.prev) {
            (Some(step), Some((pct, time))) => {
                if step > 0.0 && t.pct < pct {
                    let crossed = time + (t.time - time) * ((1.0 - pct) / step);
                    if let Some(start) = self.start {
                        self.lap.push((1.0, crossed - start));
                        if self.best.last().is_none_or(|b| crossed - start < b.1) {
                            self.best = std::mem::take(&mut self.lap);
                        }
                    }
                    self.start = Some(crossed);
                    self.lap = vec![(0.0, 0.0)];
                }
                if let Some(start) = self.start && self.lap.last().is_some_and(|l| t.pct > l.0) {
                    self.lap.push((t.pct, t.time - start));
                }
            }
            _ => self.start = None,
        }
        self.prev = Some((t.pct, t.time));
    }

    pub fn now(&self) -> Option<f64> {
        let ((pct, time), start) = (self.prev?, self.start?);
        let i = self.best.partition_point(|b| b.0 <= pct);
        let (a, b) = (self.best.get(i.checked_sub(1)?)?, self.best.get(i)?);
        Some(time - start - (a.1 + (b.1 - a.1) * (pct - a.0) / (b.0 - a.0)))
    }
}

// ---------- luzes de troca e bandeira ----------
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shift {
    pub lights: usize,
    pub flash: bool,
    pub pct: f64,
}

pub fn shift(t: &Frame, s: &Session) -> Shift {
    let or = |a: f64, b: f64| if a > 0.0 { a } else { b };
    let red = or(s.redline, 7000.0);
    let (first, last) = (or(t.lights.first, s.lights.first), or(t.lights.last, s.lights.last));
    let (from, to, blink) = if first > 0.0 && last > first {
        (first, last, or(t.lights.blink, s.lights.blink).max(last))
    } else {
        (red * 0.85, red * 0.97, red * 0.985)
    };
    Shift {
        lights: ((t.rpm - from) / (to - from) * 12.0).round().clamp(0.0, 12.0) as usize,
        flash: t.rpm >= blink,
        pct: (t.rpm / blink).clamp(0.0, 1.0),
    }
}

#[derive(Debug, PartialEq)]
pub struct Flag {
    pub text: &'static str,
    pub bg: u32,
    pub fg: u32,
}

pub fn flag(bits: u32) -> Option<&'static Flag> {
    const fn f(text: &'static str, bg: u32, fg: u32) -> Flag {
        Flag { text, bg, fg }
    }
    static FLAGS: [(u32, Flag); 8] = [
        // da mais grave para a menos grave
        (0x20000 | 0x10000, f("Preta", 0x111111, 0xffffff)),
        (0x100000, f("Reparo", 0x111111, 0xff8a1f)),
        (0x10, f("Vermelha", 0xff1f1f, 0xffffff)),
        (0x1, f("Quadriculada", 0xffffff, 0x111111)),
        (0x8 | 0x100 | 0x4000 | 0x8000, f("Amarela", 0xffe400, 0x111111)),
        (0x20, f("Azul", 0x1f6bff, 0xffffff)),
        (0x2, f("Última volta", 0xffffff, 0x111111)),
        (0x4 | 0x400, f("Verde", 0x09cf2e, 0x04240a)),
    ];
    FLAGS.iter().find(|(mask, _)| bits & mask != 0).map(|x| &x.1)
}

#[cfg(test)]
#[path = "logic_tests.rs"]
mod tests;
