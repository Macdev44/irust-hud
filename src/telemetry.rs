//! Lê a telemetria oficial do iRacing (memória compartilhada). Não toca no jogo.
use crate::logic::{CarFrame, Frame, Rpm, Session, Stop, parse_session};
use std::{collections::HashMap, mem::size_of, time::{Duration, Instant}};
use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE},
        System::{Memory::*, Threading::{OpenEventW, SYNCHRONIZATION_SYNCHRONIZE}},
    },
    core::{HSTRING, w},
};

// Cabeçalho do iRacing, em inteiros de 4 bytes a partir do início da memória.
const STATUS: usize = 1;
const SESSION_VERSION: usize = 3;
const SESSION_LEN: usize = 4;
const SESSION_OFFSET: usize = 5;
const VAR_COUNT: usize = 6;
const VAR_OFFSET: usize = 7;
const BUF_COUNT: usize = 8;
const BUF_LEN: usize = 9;
const BUFS: usize = 12; // 4 de { quadro, posição, -, - }
const VAR_SIZE: usize = 144; // { tipo, posição, quantidade, -, nome[32], descrição[64], unidade[32] }
const NAME: &str = "Local\\IRSDKMemMapFileName";

struct Var {
    kind: i32,
    offset: usize,
    count: usize,
}

struct Map {
    file: HANDLE,
    view: MEMORY_MAPPED_VIEW_ADDRESS,
    len: usize,
    event: Option<HANDLE>,
    vars: HashMap<String, Var>,
    version: Option<i32>,
    tick: i32,
}

impl Map {
    fn open(name: &str) -> Option<Self> {
        unsafe {
            let file = OpenFileMappingW(FILE_MAP_READ.0, false, &HSTRING::from(name)).ok()?;
            let view = MapViewOfFile(file, FILE_MAP_READ, 0, 0, 0);
            if view.Value.is_null() {
                let _ = CloseHandle(file);
                return None;
            }
            let mut info = MEMORY_BASIC_INFORMATION::default();
            VirtualQuery(Some(view.Value), &mut info, size_of::<MEMORY_BASIC_INFORMATION>());
            let event = OpenEventW(SYNCHRONIZATION_SYNCHRONIZE, false, w!("Local\\IRSDKDataValidEvent")).ok();
            Some(Self { file, view, len: info.RegionSize, event, vars: HashMap::new(), version: None, tick: -1 })
        }
    }

    /// Cópia de um pedaço da memória; None se o endereço que o cabeçalho deu não cabe nela.
    fn bytes(&self, offset: usize, len: usize) -> Option<Vec<u8>> {
        if offset.checked_add(len)? > self.len {
            return None;
        }
        let mut out = vec![0u8; len];
        unsafe { std::ptr::copy_nonoverlapping(self.view.Value.cast::<u8>().add(offset), out.as_mut_ptr(), len) };
        Some(out)
    }

    fn int(&self, index: usize) -> i32 {
        self.bytes(index * 4, 4).map_or(0, |b| i32::from_le_bytes(b.try_into().unwrap()))
    }

    fn read_vars(&self) -> Option<HashMap<String, Var>> {
        let count = self.int(VAR_COUNT).clamp(0, 4096) as usize;
        let table = self.bytes(self.int(VAR_OFFSET) as usize, count * VAR_SIZE)?;
        Some(table.as_chunks::<VAR_SIZE>().0.iter().map(|v| {
            let int = |i: usize| i32::from_le_bytes(v[i..i + 4].try_into().unwrap());
            let name = v[16..48].split(|b| *b == 0).next().unwrap_or_default();
            (String::from_utf8_lossy(name).into(), Var { kind: int(0), offset: int(4) as usize, count: int(8).clamp(0, 4096) as usize })
        }).collect())
    }

    fn read_session(&self) -> Option<Session> {
        let raw = self.bytes(self.int(SESSION_OFFSET) as usize, self.int(SESSION_LEN).max(0) as usize)?;
        let raw = raw.split(|b| *b == 0).next().unwrap_or_default();
        // O iRacing manda UTF-8 ou Latin-1, conforme o app.ini.
        parse_session(&String::from_utf8(raw.to_vec()).unwrap_or_else(|_| raw.iter().map(|b| *b as char).collect()))
    }

    /// O quadro mais novo, ou None se já foi lido.
    fn read_frame(&mut self) -> Option<Vec<u8>> {
        for _ in 0..3 {
            let latest = (0..self.int(BUF_COUNT).clamp(0, 4) as usize).map(|i| BUFS + i * 4).max_by_key(|i| self.int(*i))?;
            let tick = self.int(latest);
            if tick == self.tick {
                return None;
            }
            let data = self.bytes(self.int(latest + 1) as usize, self.int(BUF_LEN).max(0) as usize)?;
            if self.int(latest) == tick {
                self.tick = tick;
                return Some(data); // o jogo não escreveu por cima durante a cópia
            }
        }
        None
    }
}

impl Drop for Map {
    fn drop(&mut self) {
        unsafe {
            let _ = UnmapViewOfFile(self.view);
            let _ = CloseHandle(self.file);
            if let Some(e) = self.event {
                let _ = CloseHandle(e);
            }
        }
    }
}

fn decode(vars: &HashMap<String, Var>, data: &[u8]) -> Frame {
    // Variável que este carro não tem vale zero.
    let at = |name: &str, i: usize| -> f64 {
        let Some(v) = vars.get(name).filter(|v| i < v.count) else { return 0.0 };
        let size = match v.kind { 0 | 1 => 1, 5 => 8, _ => 4 };
        let start = v.offset.saturating_add(i * size);
        let Some(b) = data.get(start..start.saturating_add(size)) else { return 0.0 };
        match v.kind {
            0 | 1 => b[0] as f64,
            2 => i32::from_le_bytes(b.try_into().unwrap()) as f64,
            3 => u32::from_le_bytes(b.try_into().unwrap()) as f64,
            4 => f32::from_le_bytes(b.try_into().unwrap()) as f64,
            _ => f64::from_le_bytes(b.try_into().unwrap()),
        }
    };
    let (f, n, yes) = (|name| at(name, 0), |name| at(name, 0) as i32, |name| at(name, 0) != 0.0);
    Frame {
        me: n("PlayerCarIdx").max(0) as usize,
        session_num: n("SessionNum"),
        session_state: n("SessionState"),
        time: f("SessionTime"),
        time_remain: f("SessionTimeRemain"),
        time_total: f("SessionTimeTotal"),
        laps_total: n("SessionLapsTotal"),
        flags: f("SessionFlags") as u32,
        on_track: yes("IsOnTrack"),
        on_pit: yes("OnPitRoad"),
        lap: n("Lap"),
        pct: f("LapDistPct"),
        current: f("LapCurrentLapTime"),
        last: f("LapLastLapTime"),
        best: f("LapBestLapTime"),
        delta: yes("LapDeltaToBestLap_OK").then(|| f("LapDeltaToBestLap")),
        gear: n("Gear"),
        speed: f("Speed"),
        rpm: f("RPM"),
        throttle: f("Throttle"),
        brake: f("Brake"),
        clutch: if vars.contains_key("Clutch") { 1.0 - f("Clutch") } else { 0.0 }, // no iRacing, 0 é o pedal no fundo
        fuel: f("FuelLevel"),
        fuel_pct: f("FuelLevelPct"),
        vx: f("VelocityX"),
        vy: f("VelocityY"),
        north: f("YawNorth"),
        incidents: n("PlayerCarTeamIncidentCount"), // o limite vale para a equipe; sozinho é o mesmo número
        warnings: f("EngineWarnings") as u32,
        stop: Stop { flags: f("PitSvFlags") as u32, fuel: f("PitSvFuel"), fast: n("FastRepairAvailable") },
        repair: f("PitRepairLeft") + f("PitOptRepairLeft"),
        track_temp: f("TrackTempCrew"),
        air_temp: f("AirTemp"),
        wetness: n("TrackWetness"),
        rain: f("Precipitation"),
        wind: f("WindVel"),
        wind_from: f("WindDir"),
        day_time: f("SessionTimeOfDay"),
        spotter: n("CarLeftRight"),
        dist_ahead: f("CarDistAhead"),
        dist_behind: f("CarDistBehind"),
        lights: Rpm { first: f("PlayerCarSLFirstRPM"), last: f("PlayerCarSLLastRPM"), blink: f("PlayerCarSLBlinkRPM") },
        cars: (0..vars.get("CarIdxLapDistPct").map_or(0, |v| v.count))
            .map(|i| CarFrame {
                pct: at("CarIdxLapDistPct", i),
                lap: at("CarIdxLap", i) as i32,
                est: at("CarIdxEstTime", i),
                in_world: at("CarIdxTrackSurface", i) != -1.0,
                pit: at("CarIdxOnPitRoad", i) != 0.0,
                parked: at("CarIdxTrackSurface", i) == 1.0,
                pos: at("CarIdxClassPosition", i) as i32,
                last: at("CarIdxLastLapTime", i),
                best: at("CarIdxBestLapTime", i),
            })
            .collect(),
        ..Frame::default()
    }
}

pub struct Telemetry {
    name: &'static str,
    map: Option<Map>,
    pub session: Option<Session>,
    seen: Instant,  // último quadro novo
    retry: Instant, // quando tentar abrir de novo
}

impl Telemetry {
    pub fn new() -> Self {
        Self { name: NAME, map: None, session: None, seen: Instant::now(), retry: Instant::now() }
    }

    /// Sinal que o jogo dá a cada quadro.
    pub fn event(&self) -> Option<HANDLE> {
        self.map.as_ref()?.event
    }

    pub fn connected(&self) -> bool {
        self.map.is_some()
    }

    /// Quadro novo, se houver. A sessão correspondente fica em self.session.
    pub fn poll(&mut self) -> Option<Frame> {
        if self.map.is_none() {
            if Instant::now() < self.retry {
                return None;
            }
            self.retry = Instant::now() + Duration::from_secs(1);
            self.map = Map::open(self.name).filter(|m| m.int(STATUS) & 1 != 0);
            self.seen = Instant::now();
        }
        let map = self.map.as_mut()?;
        let data = map.read_frame().filter(|_| map.int(STATUS) & 1 != 0);
        let Some(data) = data else {
            if map.int(STATUS) & 1 == 0 || self.seen.elapsed() > Duration::from_millis(1500) {
                (self.map, self.session) = (None, None); // jogo fechado: solta a memória e recomeça do zero
            }
            return None;
        };
        self.seen = Instant::now();
        let version = map.int(SESSION_VERSION);
        if map.version != Some(version) {
            map.vars = map.read_vars()?;
            map.version = Some(version);
            match map.read_session() {
                Some(s) => self.session = Some(s),
                None => {
                    crate::log("Dados da sessão ilegíveis, mantendo os anteriores");
                    if self.session.is_none() {
                        map.version = None; // sem nenhuma sessão não há o que mostrar: tenta de novo no próximo quadro
                    }
                }
            }
        }
        let replay = self.session.as_ref()?.replay;
        Some(Frame { replay, ..decode(&map.vars, &data) })
    }
}

/// Escreve uma memória igual à do iRacing. Serve aos testes.
#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::INVALID_HANDLE_VALUE;

    const TEST_NAME: &str = "Local\\IRustTeste";
    const VARS: [(&str, i32, i32, i32); 9] = [ // nome, tipo, posição, quantidade
        ("PlayerCarIdx", 2, 0, 1), ("IsOnTrack", 1, 4, 1), ("SessionTime", 5, 8, 1), ("SessionFlags", 3, 16, 1), ("Speed", 4, 20, 1),
        ("LapDeltaToBestLap", 4, 24, 1), ("LapDeltaToBestLap_OK", 1, 28, 1), ("CarIdxLapDistPct", 4, 32, 3), ("CarIdxTrackSurface", 2, 44, 3),
    ];
    const BUF: usize = 5000;

    fn put(mem: *mut u8, at: usize, bytes: &[u8]) {
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), mem.add(at), bytes.len()) }
    }

    #[test]
    fn le_quadro_sessao_e_reconexao() {
        let (file, view) = unsafe {
            let file = CreateFileMappingW(INVALID_HANDLE_VALUE, None, PAGE_READWRITE, 0, 8192, &HSTRING::from(TEST_NAME)).unwrap();
            (file, MapViewOfFile(file, FILE_MAP_ALL_ACCESS, 0, 0, 0))
        };
        let mem = view.Value.cast::<u8>();
        let int = |at: usize, v: i32| put(mem, at * 4, &v.to_le_bytes());
        let session = |name: &[u8]| {
            let head = b"WeekendInfo:\n TrackLength: 4.00 km\nDriverInfo:\n Drivers:\n - CarIdx: 1\n   UserName: ";
            put(mem, 3000, &[head, name].concat());
        };
        for (i, v) in [2, 1, 60, 1, 1000, 3000, VARS.len() as i32, 1000, 2, 56].into_iter().enumerate() {
            int(i, v);
        }
        for (i, (name, kind, offset, count)) in VARS.into_iter().enumerate() {
            let at = 1000 + i * VAR_SIZE;
            [kind, offset, count].iter().enumerate().for_each(|(k, v)| put(mem, at + k * 4, &v.to_le_bytes()));
            put(mem, at + 16, name.as_bytes());
        }
        session(b"Jo\xe3o Silva\n\0"); // Latin-1
        put(mem, BUF, &1i32.to_le_bytes());
        put(mem, BUF + 4, &[1]);
        put(mem, BUF + 8, &12.5f64.to_le_bytes());
        put(mem, BUF + 16, &0x8000_0004u32.to_le_bytes());
        put(mem, BUF + 20, &50f32.to_le_bytes());
        put(mem, BUF + 24, &(-0.25f32).to_le_bytes());
        put(mem, BUF + 36, &0.75f32.to_le_bytes());
        [-1i32, 3, 1].iter().enumerate().for_each(|(i, v)| put(mem, BUF + 44 + i * 4, &v.to_le_bytes()));
        int(BUFS, 7);
        int(BUFS + 1, BUF as i32);
        int(BUFS + 4, 6);
        int(BUFS + 5, 7000);

        let mut t = Telemetry { name: TEST_NAME, ..Telemetry::new() };
        let f = t.poll().expect("primeiro quadro");
        assert_eq!((f.me, f.on_track, f.time, f.flags, f.speed, f.delta), (1, true, 12.5, 0x8000_0004, 50.0, None));
        assert_eq!(f.cars.iter().map(|c| (c.pct, c.in_world, c.parked)).collect::<Vec<_>>(), [(0.0, false, false), (0.75, true, false), (0.0, true, true)]);
        assert_eq!(t.session.as_ref().unwrap().cars[&1].name, "J. Silva");
        assert!(t.poll().is_none(), "o mesmo quadro não vem duas vezes");

        put(mem, BUF + 28, &[1]);
        int(BUFS, 8);
        assert_eq!(t.poll().unwrap().delta, Some(-0.25));

        int(BUFS + 1, i32::MAX);
        int(BUFS, 9);
        assert!(t.poll().is_none(), "endereço absurdo não é lido");

        int(STATUS, 0);
        assert!(t.poll().is_none() && !t.connected() && t.session.is_none(), "jogo fechou");
        int(STATUS, 1);
        int(BUFS, 10);
        int(BUFS + 1, BUF as i32);
        session(b"Outro Piloto\n\0"); // sessão nova com o mesmo número de versão
        t.retry = Instant::now();
        int(VAR_OFFSET, i32::MAX);
        assert!(t.poll().is_none(), "a tabela ainda não está pronta");
        int(VAR_OFFSET, 1000);
        int(BUFS, 11);
        put(mem, 3000, b"X"); // o texto da sessão também pode chegar depois
        assert!(t.poll().is_none(), "sem sessão ainda");
        put(mem, 3000, b"W");
        int(BUFS, 12);
        assert_eq!(t.poll().map(|f| f.me), Some(1), "tenta de novo no quadro seguinte");
        assert_eq!(t.session.as_ref().unwrap().cars[&1].name, "O. Piloto");
        unsafe {
            let _ = (UnmapViewOfFile(view), CloseHandle(file));
        }
    }
}
