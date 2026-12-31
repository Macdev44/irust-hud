//! Corrida simulada no mesmo formato da telemetria: serve ao Settings fora do carro, ao --demo e aos testes.
use crate::logic::{Car, CarFrame, Frame, Rpm, Session, Stop};
use std::{collections::BTreeMap, f64::consts::TAU};

const NAMES: [&str; 14] = ["A. Moreau", "S. Haas", "J. Keller", "R. Dunne", "N. Costa", "T. Lindqvist", "P. Okada", "C. Vance",
    "M. Duarte", "L. Brandt", "E. Rossi", "K. Novak", "D. Marsh", "G. Pires"];
const GRID: [i32; 14] = [1, 2, 5, 3, 8, 6, 4, 9, 7, 10, 11, 12, 13, 14];
const ME: usize = 4;
const LAP: f64 = 95.0;
const TRACK: f64 = 3000.0;

pub fn session() -> Session {
    Session {
        key: "353".into(), // Lime Rock, só pelo mapa
        car: "Mazda MX-5 Cup".into(),
        track: "Lime Rock Park".into(),
        track_len: TRACK,
        est_lap: LAP,
        redline: 7300.0,
        sectors: vec![0.0, 0.32, 0.68],
        incident_limit: 17,
        pit_limit: 60.0,
        box_pct: 0.03,
        types: BTreeMap::from([(0, "Race".into())]),
        grid: GRID.into_iter().enumerate().collect(),
        cars: (0..).zip(NAMES).map(|(i, name)| (i, Car { name: name.into(), ir: 2300 - i as i32 * 85, class: 1, est: LAP })).collect(),
        ..Session::default()
    }
}

/// Distância de cada carro até mim, em metros, ao longo do tempo.
fn offset(i: usize, sec: f64) -> f64 {
    match i {
        ME => 0.0,
        5 => 26.0 * (sec / 5.0).sin(),              // briga comigo pela esquerda
        6 => -20.0 + 24.0 * (sec / 7.5 + 2.0).sin(), // às vezes aparece pela direita
        13 => 60.0 - TRACK,                         // retardatário logo à frente
        _ => (ME as f64 - i as f64) * if i < ME { 45.0 } else { 60.0 } + 6.0 * (sec / 9.0 + i as f64).sin(),
    }
}

/// Quando a prévia começa: já com voltas, consumo e mapa para mostrar.
pub const START: f64 = 400.0;

/// A hora da simulação depois de tantos segundos de programa aberto. Recomeça antes que a corrida ou o tanque acabem.
pub fn clock(open: f64) -> f64 {
    START + open % 480.0
}

/// Uma pista inventada: onde o carro está, em metros, em cada ponto da volta.
fn road(pct: f64) -> (f64, f64) {
    let a = pct * TAU;
    let r = 1.0 + 0.28 * (2.0 * a + 0.6).sin() + 0.2 * (3.0 * a).cos() + 0.09 * (5.0 * a + 1.0).sin();
    (430.0 * r * a.sin(), 330.0 * r * a.cos())
}

pub fn frame(sec: f64) -> Frame {
    let my = 5.2 + sec / LAP; // voltas já percorridas por mim
    let pos: Vec<f64> = (0..NAMES.len()).map(|i| my + offset(i, sec) / TRACK).collect();
    let (left, right) = (offset(5, sec).abs() < 5.0, offset(6, sec).abs() < 5.0);
    // A cada volta, um dos que andam perto de mim faz a mais rápida.
    let (lap, quick) = (my as i32, |l: i32| (5 + l as usize % 3, 94.2 - l as f64 / 20.0));
    let (gear, turn) = (sec % 4.0 / 4.0, sec % 12.0);
    let (a, b) = (road(my - 1e-5), road(my + 1e-5));
    let (east, north) = ((b.0 - a.0) / (2e-5 * LAP), (b.1 - a.1) / (2e-5 * LAP)); // m/s
    Frame {
        me: ME,
        session_state: 4,
        time: sec,
        time_remain: 604800.0,
        time_total: 604800.0,
        laps_total: 15,
        flags: if sec % 40.0 > 32.0 { 0x8 } else { 0x4 },
        on_track: true,
        lap: my as i32 + 1,
        pct: my.fract(),
        current: my.fract() * LAP,
        last: 94.902 + (my as i32 * 37 % 100) as f64 / 90.0,
        best: 94.902,
        delta: Some(0.6 * (sec / 7.0).sin()),
        gear: 2 + (sec / 4.0) as i32 % 3,
        speed: 32.0 + gear * 12.0,
        rpm: 4600.0 + gear * 2700.0,
        throttle: if turn > 10.5 { 0.0 } else { (0.3 + gear * 2.0).min(1.0) },
        brake: if turn > 10.5 { (0.95 - (turn - 10.5) * 0.5).max(0.0) } else { 0.0 },
        clutch: (1.0 - sec % 4.0 / 0.25).max(0.0), // na troca de marcha
        fuel: 24.0 - sec / LAP * 1.1,
        fuel_pct: (24.0 - sec / LAP * 1.1) / 45.0,
        vx: east.hypot(north),
        north: east.atan2(north),
        incidents: (my / 1.7) as i32,
        warnings: 0x10,
        stop: Stop { flags: 0x3f, fuel: 32.0, fast: 1 },
        track_temp: 38.6,
        air_temp: 24.2,
        wetness: 1,
        wind: 3.4,
        wind_from: 0.9,
        day_time: 14.0 * 3600.0 + 620.0 + sec,
        spotter: match (left, right) { (true, true) => 4, (true, _) => 2, (_, true) => 3, _ => 1 },
        lights: Rpm { first: 5600.0, last: 7000.0, blink: 7150.0 },
        cars: pos.iter().enumerate().map(|(i, p)| CarFrame {
            pct: p.fract(),
            lap: *p as i32 + 1,
            est: p.fract() * LAP,
            in_world: true,
            parked: false,
            pit: i == 11 && !(0.08..0.87).contains(&p.fract()),
            pos: pos.iter().filter(|q| *q > p).count() as i32 + 1,
            last: if quick(lap).0 == i { quick(lap).1 } else { 94.8 + (i * 37 % 100) as f64 / 80.0 },
            best: (1..=lap).map(quick).filter(|q| q.0 == i).map(|q| q.1).fold(94.8 + i as f64 / 10.0, f64::min),
        }).collect(),
        ..Frame::default()
    }
}
