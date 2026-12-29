//! Corrida simulada no mesmo formato da telemetria: serve ao Settings fora do carro, ao --demo e aos testes.
use crate::logic::{Car, CarFrame, Frame, Rpm, Session};
use std::collections::BTreeMap;

const NAMES: [&str; 14] = ["A. Moreau", "S. Haas", "J. Keller", "R. Dunne", "Você", "T. Lindqvist", "P. Okada", "C. Vance",
    "M. Duarte", "L. Brandt", "E. Rossi", "K. Novak", "D. Marsh", "G. Pires"];
const GRID: [i32; 14] = [1, 2, 5, 3, 8, 6, 4, 9, 7, 10, 11, 12, 13, 14];
const ME: usize = 4;
const LAP: f64 = 95.0;
const TRACK: f64 = 3000.0;

pub fn session() -> Session {
    Session {
        key: "demo".into(),
        track_len: TRACK,
        est_lap: LAP,
        redline: 7300.0,
        sectors: vec![0.0, 0.32, 0.68],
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
        5 => 17.0 * (sec / 4.0).sin(),              // briga comigo pela esquerda
        6 => -9.0 + 13.0 * (sec / 6.5 + 2.0).sin(), // às vezes aparece pela direita
        13 => 60.0 - TRACK,                         // retardatário logo à frente
        _ => (ME as f64 - i as f64) * if i < ME { 45.0 } else { 60.0 } + 6.0 * (sec / 9.0 + i as f64).sin(),
    }
}

pub fn frame(sec: f64) -> Frame {
    let my = 5.2 + sec / LAP; // voltas já percorridas por mim
    let pos: Vec<f64> = (0..NAMES.len()).map(|i| my + offset(i, sec) / TRACK).collect();
    let (left, right) = (offset(5, sec).abs() < 5.0, offset(6, sec).abs() < 5.0);
    let (gear, turn) = (sec % 4.0 / 4.0, sec % 12.0);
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
        last: 95.411,
        best: 94.902,
        delta: Some(0.6 * (sec / 7.0).sin()),
        gear: 2 + (sec / 4.0) as i32 % 3,
        speed: 32.0 + gear * 12.0,
        rpm: 4600.0 + gear * 2700.0,
        throttle: if turn > 10.5 { 0.0 } else { (0.3 + gear * 2.0).min(1.0) },
        brake: if turn > 10.5 { (0.95 - (turn - 10.5) * 0.5).max(0.0) } else { 0.0 },
        fuel: 24.0 - sec / LAP * 1.1,
        spotter: match (left, right) { (true, true) => 4, (true, _) => 2, (_, true) => 3, _ => 1 },
        lights: Rpm { first: 5600.0, last: 7000.0, blink: 7150.0 },
        cars: pos.iter().enumerate().map(|(i, p)| CarFrame {
            pct: p.fract(),
            lap: *p as i32 + 1,
            est: p.fract() * LAP,
            in_world: true,
            pit: false,
            pos: pos.iter().filter(|q| *q > p).count() as i32 + 1,
            last: 94.8 + (i * 37 % 100) as f64 / 80.0,
            best: 94.2 + i as f64 / 10.0,
        }).collect(),
        ..Frame::default()
    }
}
