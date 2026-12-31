//! Cálculos do HUD, sem Windows nem iRacing: recebem um quadro de telemetria e os dados da sessão.
use std::collections::{BTreeMap, HashMap};

pub const CAR_M: f64 = 4.6; // comprimento típico de um carro, em metros
const RADAR_M: f64 = 40.0; // o maior alcance que se pode escolher para o radar
const ALONGSIDE_M: f64 = 8.0; // até onde um carro pode ser o que o spotter está avisando
const BUMPER_M: f64 = 3.0; // colados, os carros mais curtos ficam a menos que CAR_M; abaixo disto estão lado a lado
const FADE_S: f64 = 0.2; // quanto leva para um carro aparecer ou sumir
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
    pub parked: bool, // dentro do próprio box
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
    pub replay: bool,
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
    pub clutch: f64, // 1 = pedal pisado
    pub fuel: f64,
    pub fuel_pct: f64, // 0 a 1
    pub vx: f64,       // m/s para a frente do carro
    pub vy: f64,       // m/s para a esquerda dele
    pub north: f64,    // para onde aponta: 0 = norte, cresce no sentido horário
    pub incidents: i32,
    pub warnings: u32,
    pub stop: Stop,
    pub repair: f64, // segundos que faltam do conserto no box
    pub track_temp: f64,
    pub air_temp: f64,
    pub wetness: i32, // 0 = não informado, 1 = seca, 7 = encharcada
    pub rain: f64,    // 0 a 1
    pub wind: f64,    // m/s
    pub wind_from: f64, // de onde vem, medido como north
    pub day_time: f64, // hora do dia na pista, em segundos
    pub spotter: i32,
    pub dist_ahead: f64,
    pub dist_behind: f64,
    pub lights: Rpm,
    pub cars: Vec<CarFrame>,
}

/// O que está marcado para o próximo pit stop.
#[derive(Clone, Copy, Default)]
pub struct Stop {
    pub flags: u32, // ver pit.rs
    pub fuel: f64,  // litros a colocar
    pub fast: i32,  // reparos rápidos que sobram; 255 = sem limite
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
    pub car: String,
    pub track: String,
    pub fixed_setup: bool, // a sessão só aceita o setup dela
    pub replay: bool,      // um replay salvo, não uma sessão de verdade
    pub track_len: f64,
    pub est_lap: f64,
    pub lights: Rpm,
    pub redline: f64,
    pub sectors: Vec<f64>,
    pub incident_limit: i32, // 0 = sem limite
    pub pit_limit: f64,      // km/h
    pub box_pct: f64,        // onde fica a minha vaga, na volta
    pub cars: BTreeMap<usize, Car>,
    pub grid: BTreeMap<usize, i32>,
    pub types: BTreeMap<i32, String>,
}

/// Diferença entre duas posições na volta, em [-0,5; 0,5]: resolve a linha de chegada.
pub fn wrap(d: f64) -> f64 {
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
    /// Chave dentro de um grupo da seção.
    fn inner(&self, group: &str, key: &str) -> &'a str {
        let body = self.0.iter().skip_while(|l| l.trim_end().strip_prefix(' ').and_then(|l| l.strip_suffix(':')) != Some(group)).skip(1);
        body.take_while(|l| l.starts_with("  ")).filter_map(|l| Self::pair(l)).find(|(k, _)| *k == key).map_or("", |x| x.1)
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
    let real = |lap: f64| if lap > 1.0 { lap } else { 0.0 }; // em replay toda volta estimada vem como 1 segundo
    let text_of = |item: &Item, key: &str| item.get(key).unwrap_or(&"").to_string();
    let (weekend, driver) = (Section::new(text, "WeekendInfo"), Section::new(text, "DriverInfo"));
    let drivers = driver.list("Drivers");
    let me = num(driver.get("DriverCarIdx")) as i32;
    let my = |key| drivers.iter().find(|d| int(d, "CarIdx") == me).map(|d| text_of(d, key)).unwrap_or_default();
    let s = Session {
        key: format!("{}|{}", weekend.get("TrackID"), my("CarPath")),
        car: my("CarScreenName"),
        track: weekend.get("TrackDisplayName").into(),
        fixed_setup: num(weekend.inner("WeekendOptions", "IsFixedSetup")) != 0.0,
        replay: weekend.get("SimMode") == "replay",
        track_len: num(weekend.get("TrackLength")) * 1000.0,
        est_lap: real(num(driver.get("DriverCarEstLapTime"))),
        lights: Rpm {
            first: num(driver.get("DriverCarSLFirstRPM")),
            last: num(driver.get("DriverCarSLLastRPM")),
            blink: num(driver.get("DriverCarSLBlinkRPM")),
        },
        redline: num(driver.get("DriverCarRedLine")),
        incident_limit: num(weekend.inner("WeekendOptions", "IncidentLimit")) as i32, // "unlimited" vira 0
        pit_limit: num(weekend.get("TrackPitSpeedLimit")),
        box_pct: num(driver.get("DriverPitTrkPct")),
        sectors: Section::new(text, "SplitTimeInfo").list("Sectors").iter().map(|x| float(x, "SectorStartPct")).collect(),
        cars: drivers
            .iter()
            .filter(|d| int(d, "CarIsPaceCar") == 0 && int(d, "IsSpectator") == 0)
            .map(|d| {
                let car = Car { name: short_name(&text_of(d, "UserName")), ir: int(d, "IRating"), class: int(d, "CarClassID"), est: real(float(d, "CarClassEstLapTime")) };
                (int(d, "CarIdx") as usize, car)
            })
            .collect(),
        grid: Section::new(text, "QualifyResultsInfo").list("Results").iter().map(|r| (int(r, "CarIdx") as usize, int(r, "ClassPosition") + 1)).collect(),
        types: Section::new(text, "SessionInfo").list("Sessions").iter().map(|x| (int(x, "SessionNum"), text_of(x, "SessionType"))).collect(),
    };
    (s.track_len > 0.0 && !s.cars.is_empty()).then_some(s)
}

/// "iRacing setup", o carro e a pista, do jeito que vai no endereço de uma busca.
pub fn setup_search(s: Option<&Session>) -> String {
    let what = s.map_or("iRacing setup".into(), |s| format!("iRacing setup {} {}", s.car, s.track));
    what.trim_end().bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

// ---------- radar ----------
/// O iRacing não informa a posição lateral dos outros carros. O que existe é a distância ao longo da pista e o
/// aviso do spotter (esquerda/direita). Por isso só aparece como carro quem ele está apontando; de quem vem à frente
/// ou atrás, só se diz que há alguém e quão perto.
#[derive(Default)]
pub struct Radar {
    sides: HashMap<usize, (i32, f64)>, // carro -> (faixa, até quando vale)
    shown: HashMap<usize, f64>,        // carro -> quanto dele aparecia no quadro anterior
    time: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RadarCar {
    pub id: usize,
    pub d: f64,    // metros; positivo = à frente
    pub lane: i32, // -2, -1, 1, 2; 0 = lado desconhecido
    pub beside: bool, // é dele que o spotter está avisando agora
    pub shown: f64, // 0 a 1: aparece e some aos poucos junto com o aviso
}

#[derive(Default)]
pub struct RadarView {
    pub left: usize,
    pub right: usize,
    pub cars: Vec<RadarCar>,
}

impl RadarView {
    /// Quão perto está o primeiro carro à frente (way 1) ou atrás (-1), e quanto ele conta: quem já aparece ao lado, nada.
    pub fn close(&self, way: f64, range: f64) -> (f64, f64) {
        let there = self.cars.iter().filter(|c| c.d * way >= BUMPER_M).map(|c| (nearness(c.d, range), 1.0 - c.shown));
        there.fold((0.0, 0.0), |a, b| if b.0 * b.1 > a.0 * a.1 { b } else { a })
    }
}

/// 0 = a range metros ou mais, 1 = colado.
pub fn nearness(d: f64, range: f64) -> f64 {
    ((range - d.abs()) / (range - CAR_M)).clamp(0.0, 1.0)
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
            .filter(|(id, _, c)| *id != t.me && c.in_world && !c.parked && c.pit == t.on_pit)
            .map(|(id, _, c)| RadarCar { id, d: wrap(c.pct - mine) * s.track_len, lane: self.sides.get(&id).map_or(0, |x| x.0), beside: false, shown: 0.0 })
            .filter(|c| c.d.abs() <= RADAR_M)
            .collect();

        let mut near: Vec<&mut RadarCar> = list.iter_mut().filter(|c| c.d.abs() < ALONGSIDE_M).collect();
        for (i, lane) in assign(&near, left, right) {
            (near[i].lane, near[i].beside) = (lane, true);
            self.sides.insert(near[i].id, (lane, t.time + HOLD_S));
        }
        let step = (t.time - self.time).max(0.0) / FADE_S;
        for c in &mut list {
            let was = self.shown.get(&c.id).copied().unwrap_or(0.0);
            c.shown = (was + if c.beside { step } else { -step }).clamp(0.0, 1.0);
        }
        self.shown = list.iter().map(|c| (c.id, c.shown)).collect();
        self.time = t.time;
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

// ---------- volta mais rápida ----------
/// Quem acabou de fazer a volta mais rápida da sessão na sua classe. Vale durante a volta seguinte.
#[derive(Default)]
pub struct Fastest {
    session: Option<(i32, f64)>,        // número da sessão e hora do último quadro
    best: HashMap<i32, f64>,            // classe -> o tempo a bater
    holder: HashMap<i32, (usize, i32)>, // classe -> o carro e a volta em que ele fica destacado
    running: Vec<usize>,                // quem estava na pista no último quadro
}

impl Fastest {
    pub fn update(&mut self, t: &Frame, s: &Session) {
        // Só vale a volta que eu vi terminar. O que apareceu enquanto eu estava fora, ou o piloto na garagem, é só o tempo a bater.
        let following = self.session.is_some_and(|(n, time)| n == t.session_num && (0.0..2.0).contains(&(t.time - time)));
        if !following || cars(t, s).all(|(.., c)| c.best <= 0.0) {
            *self = Self::default();
        }
        self.session = Some((t.session_num, t.time));
        for (id, car, c) in cars(t, s).filter(|(.., c)| c.best > 0.0) {
            if self.best.get(&car.class).is_none_or(|best| c.best < *best) {
                self.best.insert(car.class, c.best);
                if self.running.contains(&id) {
                    // O tempo costuma sair logo depois da linha; se sair antes, a volta seguinte ainda não foi contada.
                    self.holder.insert(car.class, (id, c.lap + (c.pct > 0.5) as i32));
                }
            }
        }
        self.running.clear();
        self.running.extend(cars(t, s).filter(|(.., c)| c.in_world).map(|(id, ..)| id));
        self.holder.retain(|_, (id, lap)| t.cars.get(*id).is_some_and(|c| c.in_world && c.lap <= *lap));
    }

    pub fn has(&self, id: usize) -> bool {
        self.holder.values().any(|h| h.0 == id)
    }
}

// ---------- gaps ----------
struct Gap {
    dp: f64,    // fração de volta até o carro; positivo = à frente
    total: f64, // idem, contando voltas inteiras
    time: f64,
    laps: i32,
    lap_time: f64,
}

/// Quanto dura uma volta. Quando o iRacing não estima, vale a minha melhor, a de alguém, ou um palpite pelo tamanho da pista.
pub fn est_lap(t: &Frame, s: &Session) -> f64 {
    let known = [s.est_lap, t.best, t.cars.iter().map(|c| c.best).filter(|b| *b > 0.0).fold(f64::INFINITY, f64::min)];
    known.into_iter().find(|x| *x > 0.0 && x.is_finite()).unwrap_or(s.track_len / 40.0).max(1.0)
}

fn gap_to(t: &Frame, s: &Session, car: &Car, c: &CarFrame) -> Gap {
    let me = t.cars.get(t.me).cloned().unwrap_or_default();
    let lap = s.cars.get(&t.me).map(|c| c.est).filter(|e| *e > 0.0).unwrap_or_else(|| est_lap(t, s)).max(1.0);
    let dp = wrap(c.pct - me.pct);
    let total = (c.lap - me.lap) as f64 + c.pct - me.pct;
    // O tempo estimado de cada classe usa a volta daquela classe; converte para a minha.
    let mut time = c.est * lap / if car.est > 0.0 { car.est } else { lap } - me.est;
    time -= ((time - dp * lap) / lap).round() * lap;
    Gap { dp, total, time, laps: (total - dp).round() as i32, lap_time: lap }
}

#[derive(Default)]
pub struct Row {
    pub id: usize,
    pub me: bool,
    pub pos: i32,
    pub name: String,
    pub ir: i32,
    pub gain: Option<i32>,
    pub gap: Option<f64>,
    pub laps: i32,
    pub ahead: f64, // voltas à minha frente, com a fração
    pub time: f64,
    pub pit: bool,
}

/// Quem está em volta de mim na pista, até side carros para cada lado. Com pits, também quem está no box.
pub fn relative(t: &Frame, s: &Session, side: usize, pits: bool) -> Vec<Row> {
    let race = is_race(t, s);
    let mut rows: Vec<(f64, Row)> = cars(t, s)
        .filter(|(id, _, c)| *id == t.me || (c.in_world && (pits || !c.pit)))
        .map(|(id, car, c)| {
            let (g, me) = (gap_to(t, s, car, c), id == t.me);
            let row = Row {
                id, me, pos: c.pos, name: car.name.clone(), ir: car.ir, pit: c.pit, time: c.last,
                gap: Some(if me { 0.0 } else { g.time }), laps: if race { g.laps } else { 0 }, ..Row::default()
            };
            (if me { 0.0 } else { g.dp }, row)
        })
        .collect();
    rows.sort_by(|a, b| b.0.total_cmp(&a.0));
    let Some(i) = rows.iter().position(|r| r.1.me) else { return vec![] };
    rows.into_iter().map(|r| r.1).skip(i.saturating_sub(side)).take(i.min(side) + 1 + side).collect()
}

/// O líder e quem está em volta de mim na classificação, em até shown linhas.
/// Na corrida, a diferença é para mim (quem está à frente é positivo) ou quanto falta para o líder.
pub fn standings(t: &Frame, s: &Session, shown: usize, to_leader: bool) -> Vec<Row> {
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
            id, me: id == t.me, pos, name: car.name.clone(), ir: car.ir, pit: c.pit, time: if race { c.last } else { c.best },
            gain: grid.filter(|_| pos > 0).map(|g| g - pos), ..Row::default()
        };
        if race && !row.me && c.in_world {
            let g = gap_to(t, s, car, c);
            row.ahead = g.total;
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
    if race && to_leader && let Some((gap, ahead)) = all.first().map(|r| (if r.me { Some(0.0) } else { r.gap }, r.ahead)) {
        for r in &mut all {
            r.gap = gap.zip(if r.me { Some(0.0) } else { r.gap }).map(|(lead, g)| lead - g).filter(|g| *g > 0.0);
            r.laps = (ahead - r.ahead).trunc() as i32;
        }
    }
    // Líder sempre, mais uma janela com um terço dela à minha frente.
    let (me, window) = (all.iter().position(|r| r.me).unwrap_or(0) as isize, shown as isize - 1);
    let start = (me - window / 3).min(all.len() as isize - window).max(1) as usize;
    all.into_iter().enumerate().filter(|(i, _)| *i == 0 || (start..start + shown - 1).contains(i)).map(|x| x.1).collect()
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
    pub fn last(&self) -> Option<f64> {
        self.laps.last().copied()
    }

    pub fn most(&self) -> Option<f64> {
        self.laps.iter().copied().reduce(f64::max)
    }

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

// ---------- mapa, grid e voltas ----------
pub struct Dot {
    pub pct: f64,
    pub pos: i32,
    pub me: bool,
    pub pit: bool,
    pub laps: i32, // voltas a mais (+) ou a menos (−) que eu
}

pub fn dots(t: &Frame, s: &Session) -> Vec<Dot> {
    let race = is_race(t, s);
    let mut all: Vec<Dot> = cars(t, s)
        .filter(|(id, _, c)| *id == t.me || c.in_world)
        .map(|(id, car, c)| Dot { pct: c.pct, pos: c.pos, me: id == t.me, pit: c.pit, laps: if race { gap_to(t, s, car, c).laps } else { 0 } })
        .collect();
    all.sort_by_key(|d| d.me); // eu por último, por cima dos outros
    all
}

/// Força do grid da minha classe, pela fórmula conhecida do iRacing. None = ninguém tem iRating.
pub fn field_strength(t: &Frame, s: &Session) -> Option<f64> {
    let (class, k) = (s.cars.get(&t.me)?.class, 1600.0 / std::f64::consts::LN_2);
    let all: Vec<f64> = s.cars.values().filter(|c| c.class == class && c.ir > 0).map(|c| (-c.ir as f64 / k).exp()).collect();
    (!all.is_empty()).then(|| k * (all.len() as f64 / all.iter().sum::<f64>()).ln())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lap {
    pub number: i32,
    pub time: f64,
    pub incidents: i32,
}

/// As últimas voltas com tempo, da mais nova para a mais velha.
#[derive(Default)]
pub struct Laps {
    pub list: Vec<Lap>,
    seen: Option<(i32, f64)>, // volta em andamento e último tempo informado
    incidents: i32,           // contagem no começo da volta em andamento
    done: Option<(i32, i32)>, // volta que acabou e ainda espera o tempo, que o iRacing publica um pouco depois
}

impl Laps {
    pub const KEPT: usize = 10;

    pub fn update(&mut self, t: &Frame) {
        let Some((lap, time)) = self.seen.replace((t.lap, t.last)) else {
            self.incidents = t.incidents;
            return;
        };
        if t.lap < lap {
            self.list.clear(); // outra sessão
        }
        if t.lap != lap {
            self.done = (t.lap == lap + 1).then_some((lap, t.incidents - self.incidents));
            self.incidents = t.incidents;
        }
        if t.last != time && t.last > 0.0 && let Some((number, incidents)) = self.done.take() {
            self.list.insert(0, Lap { number, time: t.last, incidents });
            self.list.truncate(Self::KEPT);
        }
    }
}

// ---------- setores e delta ----------
/// Quanto avancei desde o quadro anterior. None em teleporte, tempo fora do carro, linha cruzada de ré ou troca de
/// sessão: o que estava sendo medido não vale.
pub fn advance(prev: Option<(f64, f64)>, t: &Frame) -> Option<f64> {
    let (pct, time) = prev?;
    let step = wrap(t.pct - pct);
    let line_backwards = step < 0.0 && t.pct > pct;
    (t.on_track && (time..time + 5.0).contains(&t.time) && (-0.001..=0.05).contains(&step) && !line_backwards).then_some(step)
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
            (Some(step), _) if idx != self.idx && step < 0.0 => self.t0 = None, // voltei de ré para o setor anterior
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

/// Compara a volta atual com a melhor volta completa que o HUD viu, ou com a última, ponto a ponto da pista.
/// O delta do iRacing só existe quando ele tem uma volta válida guardada para o carro e a pista.
#[derive(Default)]
pub struct Delta {
    best: Vec<(f64, f64)>, // (ponto da volta, tempo desde a linha); o último é (1, tempo da volta)
    last: Vec<(f64, f64)>,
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
                            self.best = self.lap.clone();
                        }
                        self.last = std::mem::take(&mut self.lap);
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

    pub fn now(&self, against_last: bool) -> Option<f64> {
        let ((pct, time), start) = (self.prev?, self.start?);
        let lap = if against_last { &self.last } else { &self.best };
        let i = lap.partition_point(|b| b.0 <= pct);
        let (a, b) = (lap.get(i.checked_sub(1)?)?, lap.get(i)?);
        Some(time - start - (a.1 + (b.1 - a.1) * (pct - a.0) / (b.0 - a.0)))
    }
}

// ---------- luzes de troca e bandeira ----------
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shift {
    pub lights: usize,
    pub flash: bool,
    pub pct: f64,
    pub top: f64, // giro em que o anel fica cheio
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
        top: blink,
    }
}

#[derive(Debug, PartialEq)]
pub struct Flag {
    pub kind: usize, // o texto está em lang.rs, nesta ordem
    pub bg: u32,
    pub fg: u32,
}

pub fn flag(bits: u32) -> Option<&'static Flag> {
    const fn f(kind: usize, bg: u32, fg: u32) -> Flag {
        Flag { kind, bg, fg }
    }
    static FLAGS: [(u32, Flag); 7] = [
        // da mais grave para a menos grave
        (0x20000 | 0x10000, f(0, 0x2a2a2a, 0xffffff)),
        (0x100000, f(1, 0x2a2a2a, 0xff8a1f)),
        (0x10, f(2, 0xe02b20, 0xffffff)),
        (0x1, f(3, 0xffffff, 0x111111)),
        (0x8 | 0x100 | 0x4000 | 0x8000, f(4, 0xf6c915, 0x111111)),
        (0x20, f(5, 0x2468d8, 0xffffff)),
        (0x2, f(6, 0xffffff, 0x111111)),
        // verde é o normal: não ocupa a tela
    ];
    FLAGS.iter().find(|(mask, _)| bits & mask != 0).map(|x| &x.1)
}

#[cfg(test)]
#[path = "logic_tests.rs"]
mod tests;
