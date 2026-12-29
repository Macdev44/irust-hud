use super::*;

fn near(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() <= tol, "{a} ≈ {b}");
}

// Pista de 4000 m, volta de 100 s. Eu sou o carro 0.
fn session(n: usize) -> Session {
    Session {
        track_len: 4000.0,
        est_lap: 100.0,
        sectors: vec![0.0, 0.3, 0.7],
        types: BTreeMap::from([(0, "Race".into())]),
        cars: (0..n).map(|i| (i, Car { name: format!("Piloto {i}"), ir: 1500, class: 1, est: 100.0 })).collect(),
        ..Session::default()
    }
}

// pcts[i] = posição do carro i na volta; o resto recebe valores normais de corrida.
fn frame(pcts: &[f64]) -> Frame {
    Frame {
        on_track: true,
        spotter: 1,
        cars: pcts
            .iter()
            .enumerate()
            .map(|(i, &pct)| CarFrame { pct, lap: 5, est: pct * 100.0, in_world: true, pit: false, pos: i as i32 + 1, last: 101.0, best: 100.0 + i as f64 })
            .collect(),
        ..Frame::default()
    }
}

fn m(metros: f64) -> f64 {
    metros / 4000.0
}

fn seen(r: &RadarView) -> Vec<(usize, i32)> {
    r.cars.iter().map(|c| (c.id, c.lane)).collect()
}

fn id(r: &Row) -> usize {
    r.name.strip_prefix("Piloto ").unwrap().parse().unwrap()
}

fn ids(rows: &[Row]) -> Vec<usize> {
    rows.iter().map(id).collect()
}

// ---------- radar ----------
#[test]
fn radar_carro_emparelhado_vai_para_o_lado_do_spotter() {
    for (spotter, lane) in [(2, -1), (3, 1)] {
        let r = Radar::default().update(&Frame { spotter, ..frame(&[0.5, 0.5 + m(1.0)]) }, &session(2));
        assert_eq!(seen(&r), [(1, lane)]);
        near(r.cars[0].d, 1.0, 0.01);
    }
}

// O erro visto na pista: um carro que passa sempre pela esquerda aparecia no meio antes e depois de emparelhar.
#[test]
fn radar_nunca_inventa_o_lado_nem_a_distancia() {
    let (mut radar, s) = (Radar::default(), session(2));
    for i in -39..=39 {
        let d = i as f64 / 2.0; // de 19,5 m atrás a 19,5 m à frente, 5 m/s
        let r = radar.update(&Frame { spotter: if d.abs() < 5.0 { 2 } else { 1 }, time: 10.0 + d / 5.0, ..frame(&[0.5, 0.5 + m(d)]) }, &s);
        let lane = if (-4.5..=19.5).contains(&d) { -1 } else { 0 }; // antes do aviso não se sabe; depois vale 3 s
        assert_eq!(seen(&r), [(1, lane)], "a {d} m");
        near(r.cars[0].d, d, 0.001);
    }
}

#[test]
fn radar_esquece_o_lado_depois_de_um_tempo_ou_em_outra_sessao() {
    let (mut radar, s) = (Radar::default(), session(2));
    let side = |time, spotter| Frame { spotter, time, ..frame(&[0.5, 0.5 + m(6.0)]) };
    radar.update(&side(10.0, 2), &s);
    assert_eq!(seen(&radar.update(&side(12.9, 1), &s)), [(1, -1)]);
    assert_eq!(seen(&radar.update(&side(13.1, 1), &s)), [(1, 0)]);
    radar.update(&side(100.0, 2), &s);
    assert_eq!(seen(&radar.update(&side(1.0, 1), &s)), [(1, 0)], "o relógio voltou");
}

#[test]
fn radar_emparelhado_sem_aviso_do_spotter_nao_e_desenhado() {
    let r = Radar::default().update(&frame(&[0.5, 0.5 - m(2.0)]), &session(2));
    assert_eq!(seen(&r), []);
}

#[test]
fn radar_cruza_a_linha_de_chegada() {
    let r = Radar::default().update(&frame(&[0.999, 0.001]), &session(2));
    near(r.cars[0].d, 8.0, 0.05);
}

#[test]
fn radar_avisa_o_lado_mesmo_sem_carro_na_distancia_esperada() {
    let r = Radar::default().update(&Frame { spotter: 2, ..frame(&[0.5, 0.9]) }, &session(2));
    assert_eq!((r.left, r.right, r.cars.len()), (1, 0, 0));
}

#[test]
fn radar_dois_carros() {
    let s = session(3);
    let f = |spotter| Frame { spotter, ..frame(&[0.5, 0.5 + m(1.0), 0.5 - m(2.0)]) };
    let lanes = |spotter| {
        let mut l: Vec<i32> = Radar::default().update(&f(spotter), &s).cars.iter().map(|c| c.lane).collect();
        l.sort();
        l
    };
    assert_eq!(lanes(4), [-1, 1]);
    assert_eq!(lanes(5), [-2, -1]);
    assert_eq!(lanes(6), [1, 2]);
}

#[test]
fn radar_quem_ja_estava_a_esquerda_continua_la() {
    let (mut radar, s) = (Radar::default(), session(3));
    radar.update(&Frame { spotter: 2, ..frame(&[0.5, 0.5 + m(3.0), 0.5 - m(15.0)]) }, &s);
    let r = radar.update(&Frame { spotter: 4, ..frame(&[0.5, 0.5 + m(4.0), 0.5 - m(1.0)]) }, &s);
    assert_eq!(seen(&r), [(1, -1), (2, 1)]);
}

#[test]
fn radar_ignora_box_fora_do_mundo_e_longe() {
    let mut f = frame(&[0.5, 0.5 + m(6.0), 0.5 + m(7.0), 0.5 + m(60.0)]);
    f.cars[1].pit = true;
    f.cars[2].in_world = false;
    assert_eq!(seen(&Radar::default().update(&f, &session(4))), []);
}

// ---------- relative ----------
#[test]
fn relative_ordena_por_distancia_comigo_no_meio() {
    let rows = relative(&frame(&[0.5, 0.52, 0.51, 0.49, 0.47]), &session(5));
    assert_eq!(ids(&rows), [1, 2, 0, 3, 4]);
    assert_eq!(rows.iter().map(|r| r.gap.unwrap().round()).collect::<Vec<_>>(), [2.0, 1.0, 0.0, -1.0, -3.0]);
}

#[test]
fn relative_cruza_a_linha() {
    let mut f = frame(&[0.99, 0.01]);
    f.cars[1].lap = 6;
    let rows = relative(&f, &session(2));
    assert_eq!((id(&rows[0]), rows[0].laps), (1, 0));
    near(rows[0].gap.unwrap(), 2.0, 0.01);
}

#[test]
fn relative_marca_volta_a_mais_e_a_menos() {
    let mut f = frame(&[0.5, 0.49, 0.51]);
    (f.cars[1].lap, f.cars[2].lap) = (6, 4);
    let rows = relative(&f, &session(3));
    assert_eq!(rows.iter().map(|r| (id(r), r.laps)).collect::<Vec<_>>(), [(2, -1), (0, 0), (1, 1)]);
}

#[test]
fn relative_no_maximo_tres_de_cada_lado_e_so_quem_esta_na_pista() {
    let mut f = frame(&[0.5, 0.51, 0.52, 0.53, 0.54, 0.49]);
    f.cars[5].in_world = false;
    assert_eq!(ids(&relative(&f, &session(6))), [3, 2, 1, 0]);
}

// ---------- classificação ----------
#[test]
fn classificacao_lider_sempre_e_janela_em_volta_de_mim() {
    let pcts: Vec<f64> = (0..12).map(|i| 0.9 - i as f64 * 0.01).collect();
    let rows = standings(&Frame { me: 7, ..frame(&pcts) }, &session(12));
    assert_eq!(rows.iter().map(|r| r.pos).collect::<Vec<_>>(), [1, 6, 7, 8, 9, 10, 11]);
    assert_eq!(rows.iter().find(|r| r.me).unwrap().pos, 8);
}

#[test]
fn classificacao_ganho_de_posicao_e_voltas() {
    let mut f = frame(&[0.5, 0.6, 0.5]);
    f.cars[1].lap = 7;
    (f.cars[0].pos, f.cars[1].pos) = (2, 1);
    let rows = standings(&f, &Session { grid: BTreeMap::from([(0, 5), (1, 1)]), ..session(3) });
    assert_eq!(rows.iter().map(|r| (id(r), r.gain, r.laps)).collect::<Vec<_>>(), [(1, Some(0), 2), (0, Some(3), 0), (2, None, 0)]);
}

#[test]
fn classificacao_multiclasse_mostra_so_a_minha() {
    let mut s = session(3);
    s.cars.get_mut(&1).unwrap().class = 2;
    assert_eq!(ids(&standings(&frame(&[0.5, 0.6, 0.4]), &s)), [0, 2]);
}

#[test]
fn classificacao_vazia_nao_quebra() {
    assert!(standings(&Frame::default(), &Session::default()).is_empty());
    assert!(relative(&Frame::default(), &session(3)).is_empty());
}

// ---------- combustível ----------
fn tank(f: &mut Fuel, lap: i32, fuel: f64, on_pit: bool) {
    f.update(&Frame { on_track: true, on_pit, lap, fuel, ..Frame::default() });
}

#[test]
fn combustivel_so_conta_volta_completa() {
    let mut f = Fuel::default();
    tank(&mut f, 1, 20.0, false);
    tank(&mut f, 2, 19.5, false);
    assert_eq!(f.per_lap(), None, "a primeira volta foi parcial");
    tank(&mut f, 3, 18.5, false);
    near(f.per_lap().unwrap(), 1.0, 0.01);
}

#[test]
fn combustivel_ignora_volta_com_box_ou_reabastecimento() {
    let mut f = Fuel::default();
    for (lap, fuel, pit) in [(1, 20.0, false), (2, 19.0, false), (3, 18.0, false), (3, 17.8, true), (3, 40.0, false), (4, 39.0, false)] {
        tank(&mut f, lap, fuel, pit);
    }
    near(f.per_lap().unwrap(), 1.0, 0.01);
    tank(&mut f, 5, 36.0, false);
    near(f.per_lap().unwrap(), 2.0, 0.01);
}

#[test]
fn voltas_ate_o_fim() {
    let base = Frame { session_state: 4, lap: 6, pct: 0.5, laps_total: 15, time_remain: 604800.0, best: 100.0, ..Frame::default() };
    let s = session(1);
    near(laps_to_go(&base, &s).unwrap(), 9.5, 0.01);
    near(laps_to_go(&Frame { laps_total: 32767, time_remain: 420.0, ..base.clone() }, &s).unwrap(), 4.5, 0.01);
    assert_eq!(laps_to_go(&Frame { laps_total: 32767, ..base.clone() }, &s), None, "sem limite nenhum");
    assert_eq!(laps_to_go(&base, &Session { types: BTreeMap::from([(0, "Practice".into())]), ..s }), None);
}

// ---------- setores e delta ----------
fn at(time: f64, pct: f64) -> Frame {
    Frame { on_track: true, time, pct: pct.rem_euclid(1.0), ..Frame::default() }
}

#[test]
fn setores_medem_o_cruzamento_interpolado() {
    let (mut sec, s) = (Sectors::default(), session(1));
    for i in 0..=500 {
        let t = i as f64 / 2.0; // 100 s por volta, uma amostra a cada 0,5 s
        sec.update(&at(t, 0.9 + t / 100.0), &s);
    }
    near(sec.last[&0].time, 30.0, 0.02);
    near(sec.last[&0].diff.unwrap(), 0.0, 0.02);
}

#[test]
fn setores_teleporte_descarta_o_setor_em_andamento() {
    let (mut sec, s) = (Sectors::default(), session(1));
    for i in 0..=40 {
        let t = i as f64 / 2.0;
        sec.update(&at(t, 0.95 + t / 100.0), &s);
    }
    sec.update(&at(21.0, 0.69), &s);
    sec.update(&at(22.0, 0.701), &s);
    assert!(!sec.last.contains_key(&1));
}

// Voltas de duração dada, a 60 quadros por segundo; devolve o delta no fim de cada volta e no meio da última.
fn drive(delta: &mut Delta, laps: &[f64]) -> Vec<Option<f64>> {
    let (mut t0, mut out) = (delta.prev.map_or(0.0, |p| p.1), vec![]);
    for &lap in laps {
        for i in 1..=(lap * 60.0) as usize {
            delta.update(&at(t0 + i as f64 / 60.0, (i as f64 / 60.0 / lap).min(1.0 - 1e-9)));
        }
        out.push(delta.now());
        t0 += lap;
    }
    out
}

#[test]
fn delta_compara_com_a_melhor_volta_completa() {
    let mut d = Delta::default();
    let r = drive(&mut d, &[100.0, 100.0, 98.0, 101.0]);
    assert_eq!((r[0], r[1]), (None, None), "a primeira passagem pela linha abre a volta; sem volta completa não há com o que comparar");
    near(r[2].unwrap(), -2.0, 0.05);
    near(r[3].unwrap(), 3.0, 0.05); // agora contra a de 98
}

#[test]
fn delta_box_teleporte_e_outra_sessao_descartam_a_volta() {
    let mut d = Delta::default();
    drive(&mut d, &[100.0, 100.0, 100.0]);
    d.update(&Frame { on_pit: true, ..at(300.1, 0.001) });
    assert_eq!(d.now(), None);
    d.update(&at(300.2, 0.9)); // teleporte perto da linha: não pode virar volta recorde
    d.update(&at(300.3, 0.93));
    d.update(&at(303.0, 0.96));
    d.update(&at(303.5, 0.001));
    near(d.best.last().unwrap().1, 100.0, 0.05);
    d.update(&at(1.0, 0.002));
    assert_eq!(d.now(), None, "o relógio voltou");
}

// ---------- luzes de troca, bandeira e sessão ----------
#[test]
fn luzes_de_troca_usam_o_giro_do_carro_ou_o_corte() {
    let f = |rpm, first| Frame { rpm, lights: Rpm { first, last: first * 1.4, blink: first * 1.44 }, ..Frame::default() };
    let s = Session { redline: 7000.0, ..session(1) };
    assert_eq!(shift(&f(4000.0, 5000.0), &s), Shift { lights: 0, flash: false, pct: 4000.0 / 7200.0 });
    assert_eq!(shift(&f(6000.0, 5000.0), &s).lights, 6);
    assert!(shift(&f(7250.0, 5000.0), &s).flash);
    assert!(shift(&f(6990.0, 0.0), &s).flash);
    assert_eq!(shift(&f(3000.0, 0.0), &s).lights, 0);
}

#[test]
fn bandeira_mais_grave_vence() {
    let text = |bits| flag(bits).map(|f| f.text);
    assert_eq!(text(0x4 | 0x8), Some("Amarela"));
    assert_eq!(text(0x20), Some("Azul"));
    assert_eq!(text(0x10000 | 0x8), Some("Preta"));
    assert_eq!(text(0), None);
}

#[test]
fn sessao_le_o_texto_do_iracing() {
    // Nome que quebraria um leitor de YAML, carro de segurança e uma lista dentro de outra.
    let text = r#"---
WeekendInfo:
 TrackID: 12
 TrackLength: 3.70 km
 WeekendOptions:
  TrackID: 99
SessionInfo:
 Sessions:
 - SessionNum: 0
   SessionType: Practice
   ResultsPositions:
   - Position: 1
     SessionNum: 7
     CarIdx: 1
   ResultsFastestLap:
   - CarIdx: 255
 - SessionNum: 1
   SessionType: Race
QualifyResultsInfo:
 Results:
 - Position: 0
   ClassPosition: 0
   CarIdx: 1
DriverInfo:
 DriverCarIdx: 1
 DriverCarEstLapTime: 98.5
 DriverCarRedLine: 7200.000
 DriverTires:
 - TireIndex: 0
   TireCompoundType: "Hard"
 Drivers:
 - CarIdx: 0
   UserName: Pace Car
   CarIsPaceCar: 1
   IsSpectator: 0
 - CarIdx: 1
   UserName: João "Zé: o tal" da Silva
   TeamName: @time: 'x'
   CarPath: mx5
   IRating: 1837
   CarClassID: 0
   CarClassEstLapTime: 98.5
   CarIsPaceCar: 0
   IsSpectator: 0
SplitTimeInfo:
 Sectors:
 - SectorNum: 0
   SectorStartPct: 0.000000
 - SectorNum: 1
   SectorStartPct: 0.335000
...
"#;
    // O mesmo texto com as listas mais recuadas, que também é válido.
    let wider: String = text.lines().map(|l| if l.starts_with(" - ") || l.starts_with("   ") { format!(" {l}\n") } else { format!("{l}\n") }).collect();
    for text in [text, &wider] {
        let s = parse_session(text).unwrap();
        assert_eq!((s.key.as_str(), s.track_len, s.est_lap, s.redline), ("12|mx5", 3700.0, 98.5, 7200.0));
        assert_eq!(s.cars.keys().collect::<Vec<_>>(), [&1]);
        assert_eq!((s.cars[&1].name.as_str(), s.cars[&1].ir), ("J. Silva", 1837));
        assert_eq!((s.grid[&1], s.sectors.as_slice()), (1, [0.0, 0.335].as_slice()));
        assert_eq!(s.types.values().collect::<Vec<_>>(), ["Practice", "Race"]);
    }
    assert!(parse_session("lixo").is_none());
}
