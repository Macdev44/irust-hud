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
            .map(|(i, &pct)| CarFrame { pct, lap: 5, est: pct * 100.0, in_world: true, pit: false, parked: false, pos: i as i32 + 1, last: 101.0, best: 100.0 + i as f64 })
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

// O spotter é quem sabe o lado: o carro aparece com o aviso dele e some com ele, sem piscar.
#[test]
fn radar_carro_so_aparece_enquanto_o_spotter_avisa() {
    let (mut radar, s) = (Radar::default(), session(2));
    let mut shown = |time, spotter, d| radar.update(&Frame { time, spotter, ..frame(&[0.5, 0.5 + m(d)]) }, &s).cars[0].shown;
    assert_eq!(shown(1.0, 1, -9.0), 0.0, "atrás, sem lado");
    near(shown(1.1, 2, -5.0), 0.5, 0.01);
    assert_eq!(shown(2.0, 2, -4.0), 1.0);
    near(shown(2.05, 1, 5.0), 0.75, 0.01);
    assert_eq!(shown(3.0, 1, 9.0), 0.0, "passou: não se sabe mais o lado dele");
    assert_eq!(shown(0.5, 1, 9.0), 0.0, "o relógio voltou");
}

#[test]
fn radar_acende_a_frente_e_atras_conforme_a_distancia() {
    let red = |cars: &[f64]| {
        let pcts: Vec<f64> = std::iter::once(0.5).chain(cars.iter().map(|d| 0.5 + m(*d))).collect();
        let r = Radar::default().update(&frame(&pcts), &session(pcts.len()));
        assert!(r.cars.iter().all(|c| c.shown == 0.0), "sem lado não aparece carro");
        (r.close(1.0, 20.0).0, r.close(-1.0, 20.0).0)
    };
    assert_eq!(red(&[25.0, -21.0]), (0.0, 0.0), "fora do alcance");
    let (far, close) = (red(&[15.0]), red(&[8.0]));
    assert!(0.0 < far.0 && far.0 < close.0 && close.0 < 1.0 && (far.1, close.1) == (0.0, 0.0), "mais forte quanto mais perto: {far:?} {close:?}");
    assert_eq!(red(&[3.9]), (1.0, 0.0), "colado; o MX-5 tem 3,9 m");
    assert_eq!(red(&[-3.9, -15.0]), (0.0, 1.0), "vale o mais perto");
    assert_eq!(red(&[-2.0]), (0.0, 0.0), "emparelhado sem aviso do spotter está longe para o lado");
}

// A foto da pista: um carro emparelhado à esquerda e outro à frente, um pouco para o lado.
#[test]
fn radar_um_ao_lado_e_outro_a_frente() {
    let (mut radar, s) = (Radar::default(), session(3));
    let f = |time| Frame { time, spotter: 2, ..frame(&[0.5, 0.5 + m(1.0), 0.5 + m(9.6)]) };
    radar.update(&f(1.0), &s);
    let r = radar.update(&f(2.0), &s);
    assert_eq!(r.cars.iter().map(|c| (c.id, c.shown)).collect::<Vec<_>>(), [(1, 1.0), (2, 0.0)]);
    near(r.close(1.0, 20.0).0, (20.0 - 9.6) / (20.0 - CAR_M), 0.001);
    assert_eq!(r.close(-1.0, 20.0), (0.0, 0.0));
}

// Quem emparelha some da ponta aos poucos, mas na cor da distância dele: sem um clarão amarelo no caminho.
#[test]
fn radar_quem_emparelha_apaga_na_ponta_sem_mudar_de_cor() {
    let (mut radar, s) = (Radar::default(), session(2));
    let mut end = |time, spotter| radar.update(&Frame { time, spotter, ..frame(&[0.5, 0.5 - m(4.5)]) }, &s).close(-1.0, 12.0);
    assert_eq!(end(1.0, 1), (1.0, 1.0));
    let (near_, part) = end(1.1, 2);
    assert_eq!(near_, 1.0);
    near(part, 0.5, 0.01);
    assert_eq!(end(2.0, 2).1, 0.0);
}

#[test]
fn radar_marca_so_o_carro_que_o_spotter_esta_avisando() {
    let (mut radar, s) = (Radar::default(), session(3));
    let mut beside = |time, spotter, d: [f64; 2]| {
        let r = radar.update(&Frame { spotter, time, ..frame(&[0.5, 0.5 + m(d[0]), 0.5 + m(d[1])]) }, &s);
        r.cars.iter().map(|c| (c.id, c.lane, c.beside)).collect::<Vec<_>>()
    };
    assert_eq!(beside(1.0, 2, [1.0, -15.0]), [(1, -1, true), (2, 0, false)]);
    assert_eq!(beside(2.0, 1, [7.0, -15.0]), [(1, -1, false), (2, 0, false)], "passou: o lado continua, o aviso não");
    assert_eq!(beside(3.0, 2, [12.0, -1.0]), [(1, -1, false), (2, -1, true)], "o aviso agora é do outro");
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

// No box, os vizinhos estacionados deixariam o radar aceso o tempo todo; quem passa andando pelo pit continua valendo.
#[test]
fn radar_ignora_quem_esta_parado_no_box() {
    let mut f = Frame { on_pit: true, ..frame(&[0.5, 0.5 + m(8.0), 0.5 - m(8.0)]) };
    f.cars.iter_mut().for_each(|c| (c.pit, c.parked) = (true, true));
    assert_eq!(seen(&Radar::default().update(&f, &session(3))), []);
    f.cars[2].parked = false;
    assert_eq!(seen(&Radar::default().update(&f, &session(3))), [(2, 0)]);
}

// ---------- relative ----------
#[test]
fn relative_ordena_por_distancia_comigo_no_meio() {
    let rows = relative(&frame(&[0.5, 0.52, 0.51, 0.49, 0.47]), &session(5), 3, true);
    assert_eq!(ids(&rows), [1, 2, 0, 3, 4]);
    assert_eq!(rows.iter().map(|r| r.gap.unwrap().round()).collect::<Vec<_>>(), [2.0, 1.0, 0.0, -1.0, -3.0]);
}

#[test]
fn relative_cruza_a_linha() {
    let mut f = frame(&[0.99, 0.01]);
    f.cars[1].lap = 6;
    let rows = relative(&f, &session(2), 3, true);
    assert_eq!((id(&rows[0]), rows[0].laps), (1, 0));
    near(rows[0].gap.unwrap(), 2.0, 0.01);
}

#[test]
fn relative_marca_volta_a_mais_e_a_menos() {
    let mut f = frame(&[0.5, 0.49, 0.51]);
    (f.cars[1].lap, f.cars[2].lap) = (6, 4);
    let rows = relative(&f, &session(3), 3, true);
    assert_eq!(rows.iter().map(|r| (id(r), r.laps)).collect::<Vec<_>>(), [(2, -1), (0, 0), (1, 1)]);
}

#[test]
fn relative_no_maximo_tres_de_cada_lado_e_so_quem_esta_na_pista() {
    let mut f = frame(&[0.5, 0.51, 0.52, 0.53, 0.54, 0.49]);
    f.cars[5].in_world = false;
    assert_eq!(ids(&relative(&f, &session(6), 3, true)), [3, 2, 1, 0]);
}

#[test]
fn relative_quantos_de_cada_lado_e_sem_quem_esta_no_box() {
    let mut f = frame(&[0.5, 0.51, 0.52, 0.53, 0.49, 0.48]);
    f.cars[1].pit = true;
    assert_eq!(ids(&relative(&f, &session(6), 1, true)), [1, 0, 4]);
    assert_eq!(ids(&relative(&f, &session(6), 5, true)), [3, 2, 1, 0, 4, 5]);
    assert_eq!(ids(&relative(&f, &session(6), 1, false)), [2, 0, 4]);
    f.cars[0].pit = true;
    assert_eq!(ids(&relative(&f, &session(6), 1, false)), [2, 0, 4], "eu apareço sempre");
}

// ---------- classificação ----------
#[test]
fn classificacao_lider_sempre_e_janela_em_volta_de_mim() {
    let pcts: Vec<f64> = (0..12).map(|i| 0.9 - i as f64 * 0.01).collect();
    let rows = standings(&Frame { me: 7, ..frame(&pcts) }, &session(12), 7, false);
    assert_eq!(rows.iter().map(|r| r.pos).collect::<Vec<_>>(), [1, 6, 7, 8, 9, 10, 11]);
    assert_eq!(rows.iter().find(|r| r.me).unwrap().pos, 8);
}

#[test]
fn classificacao_mostra_quantas_linhas_eu_escolher() {
    let pcts: Vec<f64> = (0..12).map(|i| 0.9 - i as f64 * 0.01).collect();
    let shown = |me, n| standings(&Frame { me, ..frame(&pcts) }, &session(12), n, false).iter().map(|r| r.pos).collect::<Vec<_>>();
    assert_eq!(shown(7, 3), [1, 8, 9]);
    assert_eq!(shown(7, 5), [1, 7, 8, 9, 10]);
    assert_eq!(shown(0, 3), [1, 2, 3]);
    assert_eq!(shown(11, 3), [1, 11, 12]);
    assert_eq!(shown(7, 15), (1..=12).collect::<Vec<_>>());
}

#[test]
fn classificacao_ganho_de_posicao_e_voltas() {
    let mut f = frame(&[0.5, 0.6, 0.5]);
    f.cars[1].lap = 7;
    (f.cars[0].pos, f.cars[1].pos) = (2, 1);
    let rows = standings(&f, &Session { grid: BTreeMap::from([(0, 5), (1, 1)]), ..session(3) }, 7, false);
    assert_eq!(rows.iter().map(|r| (id(r), r.gain, r.laps)).collect::<Vec<_>>(), [(1, Some(0), 2), (0, Some(3), 0), (2, None, 0)]);
}

#[test]
fn classificacao_diferenca_para_o_lider() {
    // O 2 está a menos de uma volta de mim e a mais de uma do líder.
    let mut f = frame(&[0.5, 0.56, 0.52]);
    f.cars[2].lap = 4;
    (f.cars[0].pos, f.cars[1].pos) = (2, 1);
    let rows = |leader| standings(&f, &session(3), 7, leader).into_iter().map(|r| (id(&r), r.gap.map(|g| g.round()), r.laps)).collect::<Vec<_>>();
    assert_eq!(rows(false), [(1, Some(6.0), 0), (0, None, 0), (2, Some(-98.0), 0)]);
    assert_eq!(rows(true), [(1, None, 0), (0, Some(6.0), 0), (2, Some(104.0), 1)]);
}

#[test]
fn classificacao_multiclasse_mostra_so_a_minha() {
    let mut s = session(3);
    s.cars.get_mut(&1).unwrap().class = 2;
    assert_eq!(ids(&standings(&frame(&[0.5, 0.6, 0.4]), &s, 7, false)), [0, 2]);
}

#[test]
fn classificacao_vazia_nao_quebra() {
    assert!(standings(&Frame::default(), &Session::default(), 7, false).is_empty());
    assert!(relative(&Frame::default(), &session(3), 3, true).is_empty());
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
        out.push(delta.now(false));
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
fn delta_compara_com_a_ultima_volta() {
    let mut d = Delta::default();
    drive(&mut d, &[100.0, 98.0, 103.0, 101.0]); // termina no fim da volta de 101
    near(d.now(false).unwrap(), 3.0, 0.05);
    near(d.now(true).unwrap(), -2.0, 0.05);
}

#[test]
fn delta_box_teleporte_e_outra_sessao_descartam_a_volta() {
    let mut d = Delta::default();
    drive(&mut d, &[100.0, 100.0, 100.0]);
    d.update(&Frame { on_pit: true, ..at(300.1, 0.001) });
    assert_eq!(d.now(false), None);
    d.update(&at(300.2, 0.9)); // teleporte perto da linha: não pode virar volta recorde
    d.update(&at(300.3, 0.93));
    d.update(&at(303.0, 0.96));
    d.update(&at(303.5, 0.001));
    near(d.best.last().unwrap().1, 100.0, 0.05);
    d.update(&at(1.0, 0.002));
    assert_eq!(d.now(false), None, "o relógio voltou");
}

// Rodei, voltei de ré por cima da linha e passei de novo: isso não é uma volta de poucos segundos.
#[test]
fn delta_de_re_na_linha_nao_vira_volta_recorde() {
    let mut d = Delta::default();
    drive(&mut d, &[100.0, 100.0, 100.0]);
    let path = (0..40).map(|i| i as f64).chain((0..80).map(|i| 40.0 - i as f64)).chain((0..80).map(|i| i as f64 - 40.0));
    for (i, step) in path.enumerate() {
        d.update(&at(300.0 + (i + 1) as f64 / 60.0, 1.0 + step * 0.0001));
    }
    near(d.best.last().unwrap().1, 100.0, 0.05);
}

#[test]
fn setores_de_re_e_fora_do_carro_nao_viram_tempo() {
    let (mut sec, s) = (Sectors::default(), session(1));
    let mut go = |time: f64, pct: f64| {
        sec.update(&at(time, pct), &s);
        sec.last.get(&0).map(|x| x.time)
    };
    for i in 0..=62 {
        go(i as f64 / 2.0, 0.99 + i as f64 / 200.0); // 0,5% da volta a cada meio segundo: cruza 0,3 perto dos 31 s
    }
    let first = go(31.5, 0.305).unwrap();
    near(first, 30.0, 0.6);
    for (i, pct) in [0.3045, 0.304, 0.3035, 0.303, 0.3025, 0.302, 0.3015, 0.301, 0.3005, 0.3, 0.2995, 0.299, 0.3, 0.301].into_iter().enumerate() {
        assert_eq!(go(32.0 + i as f64 / 10.0, pct), Some(first), "de ré em {pct}");
    }
    // saí do carro no meio do setor 2 e voltei ao mesmo lugar dez minutos depois
    go(34.0, 0.34);
    go(634.0, 0.34);
    for i in 1..=80 {
        go(634.0 + i as f64 / 2.0, 0.34 + i as f64 / 200.0);
    }
    assert!(!sec.last.contains_key(&1), "{:?}", sec.last.get(&1).map(|x| x.time));
}

// ---------- luzes de troca, bandeira e sessão ----------
#[test]
fn luzes_de_troca_usam_o_giro_do_carro_ou_o_corte() {
    let f = |rpm, first| Frame { rpm, lights: Rpm { first, last: first * 1.4, blink: first * 1.44 }, ..Frame::default() };
    let s = Session { redline: 7000.0, ..session(1) };
    assert_eq!(shift(&f(4000.0, 5000.0), &s), Shift { lights: 0, flash: false, pct: 4000.0 / 7200.0, top: 7200.0 });
    assert_eq!(shift(&f(6000.0, 5000.0), &s).lights, 6);
    assert!(shift(&f(7250.0, 5000.0), &s).flash);
    assert!(shift(&f(6990.0, 0.0), &s).flash);
    assert_eq!(shift(&f(3000.0, 0.0), &s).lights, 0);
}

#[test]
fn bandeira_mais_grave_vence() {
    crate::lang::set(7);
    let text = |bits| flag(bits).map(|f| crate::lang::t().flags[f.kind]);
    assert_eq!(text(0x4 | 0x8), Some("Amarela"));
    assert_eq!(text(0x20), Some("Azul"));
    assert_eq!(text(0x10000 | 0x8), Some("Preta"));
    assert_eq!(text(0x4 | 0x400), None, "verde é o normal");
    assert_eq!(text(0), None);
}

#[test]
fn sessao_le_o_texto_do_iracing() {
    // Nome que quebraria um leitor de YAML, carro de segurança e uma lista dentro de outra.
    let text = r#"---
WeekendInfo:
 TrackID: 12
 TrackLength: 3.70 km
 TrackDisplayName: Autódromo José & Filhos
 WeekendOptions:
  TrackID: 99
  IncidentLimit: 17
  IsFixedSetup: 1
 TrackPitSpeedLimit: 72.00 kph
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
 DriverPitTrkPct: 0.029141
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
   CarScreenName: Mazda MX-5 Cup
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
        assert_eq!((s.incident_limit, s.pit_limit, s.box_pct), (17, 72.0, 0.029141));
        assert_eq!((s.car.as_str(), s.track.as_str(), s.fixed_setup), ("Mazda MX-5 Cup", "Autódromo José & Filhos", true));
        assert_eq!(setup_search(Some(&s)), "iRacing%20setup%20Mazda%20MX%2D5%20Cup%20Aut%C3%B3dromo%20Jos%C3%A9%20%26%20Filhos");
        assert_eq!(s.cars.keys().collect::<Vec<_>>(), [&1]);
        assert_eq!((s.cars[&1].name.as_str(), s.cars[&1].ir), ("J. Silva", 1837));
        assert_eq!((s.grid[&1], s.sectors.as_slice()), (1, [0.0, 0.335].as_slice()));
        assert_eq!(s.types.values().collect::<Vec<_>>(), ["Practice", "Race"]);
    }
    let free = parse_session(&text.replace("IncidentLimit: 17", "IncidentLimit: unlimited")).unwrap();
    assert_eq!(free.incident_limit, 0);
    assert!(!parse_session(&text.replace("IsFixedSetup: 1", "IsFixedSetup: 0")).unwrap().fixed_setup);
    let tape = parse_session(&text.replace(" TrackID: 12\n", " TrackID: 12\n SimMode: replay\n").replace("98.5", "1.0000")).unwrap();
    assert_eq!((tape.replay, tape.est_lap, tape.cars[&1].est), (true, 0.0, 0.0), "num replay salvo a volta estimada vem como 1 segundo");
    assert!(!free.replay && !parse_session(&text.replace(" TrackID: 12\n", " TrackID: 12\n SimMode: full\n")).unwrap().replay);
    assert_eq!(setup_search(None), "iRacing%20setup");
    assert!(parse_session("lixo").is_none());
}

// ---------- voltas e grid ----------
#[test]
fn ultimas_voltas_com_o_tempo_que_chega_atrasado() {
    let mut l = Laps::default();
    let mut go = |lap, last, incidents| l.update(&Frame { lap, last, incidents, ..Frame::default() });
    go(3, 99.0, 2); // entrei no meio da sessão: a volta 2 não é minha para mostrar
    go(4, 99.0, 4);
    go(4, 98.5, 4); // o tempo da volta 3 chegou uns quadros depois
    go(5, -1.0, 5); // volta 4 sem tempo válido
    go(6, -1.0, 5);
    go(6, 97.0, 6);
    assert_eq!(l.list, [Lap { number: 5, time: 97.0, incidents: 0 }, Lap { number: 3, time: 98.5, incidents: 2 }]);
}

#[test]
fn ultimas_voltas_recomecam_em_outra_sessao() {
    let mut l = Laps::default();
    let mut go = |lap, last| l.update(&Frame { lap, last, ..Frame::default() });
    go(8, 99.0);
    go(9, 99.0);
    go(9, 98.0); // treino
    go(0, 98.0); // corrida
    assert!(l.list.is_empty());
}

#[test]
fn forca_do_grid() {
    let mut s = session(3);
    near(field_strength(&Frame::default(), &s).unwrap(), 1500.0, 0.01);
    s.cars.get_mut(&1).unwrap().ir = 3000;
    s.cars.get_mut(&2).unwrap().class = 2;
    near(field_strength(&Frame::default(), &s).unwrap(), 2130.3, 0.1); // abaixo da média: quem tem pouco pesa mais
    s.cars.values_mut().for_each(|c| c.ir = 0);
    assert_eq!(field_strength(&Frame::default(), &s), None);
}

// ---------- volta mais rápida ----------
#[test]
fn volta_mais_rapida_destaca_durante_a_volta_seguinte() {
    let (mut f, s) = (Fastest::default(), session(3));
    // (volta, melhor tempo) de cada carro -> quem está destacado
    let mut go = |time, cars: [(i32, f64); 3]| {
        let mut t = Frame { time, ..frame(&[0.1; 3]) };
        t.cars.iter_mut().zip(cars).for_each(|(c, (lap, best))| (c.lap, c.best) = (lap, best));
        f.update(&t, &s);
        (0..3).filter(|&id| f.has(id)).collect::<Vec<_>>()
    };
    assert_eq!(go(1.0, [(1, -1.0), (1, -1.0), (1, -1.0)]), [], "ninguém tem volta");
    assert_eq!(go(2.0, [(1, -1.0), (2, 99.0), (1, -1.0)]), [1], "a primeira volta da corrida");
    assert_eq!(go(3.0, [(2, 98.0), (2, 99.0), (2, 99.5)]), [0], "eu também; só um de cada vez");
    assert_eq!(go(4.0, [(2, 98.0), (3, 98.5), (3, 98.2)]), [0], "melhorar a própria volta não basta");
    assert_eq!(go(5.0, [(3, 98.0), (3, 98.5), (3, 98.2)]), [], "completou a volta seguinte");
    assert_eq!(go(6.0, [(4, 98.0), (4, 98.5), (4, 98.2)]), [], "e continua assim enquanto ninguém baixar");
    assert_eq!(go(7.0, [(5, 97.5), (5, 98.5), (5, 98.2)]), [0], "de novo, só com outra mais rápida");
    assert_eq!(go(8.0, [(5, 97.5), (5, 98.5), (5, 98.2)]), [0]);
}

#[test]
fn volta_mais_rapida_de_antes_de_eu_entrar_e_de_outra_sessao_nao_conta() {
    let (mut f, s) = (Fastest::default(), session(2));
    let mut go = |time, session_num, lap, best: [f64; 2]| {
        let mut t = Frame { time, session_num, ..frame(&[0.1; 2]) };
        t.cars.iter_mut().zip(best).for_each(|(c, best)| (c.lap, c.best) = (lap, best));
        f.update(&t, &s);
        (0..2).filter(|&id| f.has(id)).collect::<Vec<_>>()
    };
    assert_eq!(go(50.0, 0, 5, [99.0, 98.0]), [], "já estava feita quando entrei");
    assert_eq!(go(51.0, 0, 6, [97.0, 98.0]), [0]);
    assert_eq!(go(52.0, 1, 6, [97.0, 98.0]), [], "outra sessão, ainda com os tempos da anterior");
    assert_eq!(go(53.0, 1, 1, [-1.0, -1.0]), []);
    assert_eq!(go(54.0, 1, 2, [-1.0, 105.0]), [1], "na corrida os tempos começam de novo");
    assert_eq!(go(3.0, 1, 2, [104.0, 105.0]), [], "o relógio voltou: é outra sala");
}

#[test]
fn volta_mais_rapida_uma_por_classe_e_so_para_quem_esta_na_pista() {
    let (mut f, mut s) = (Fastest::default(), session(3));
    s.cars.get_mut(&2).unwrap().class = 2;
    let mut t = frame(&[0.1, 0.99, 0.1]);
    t.cars.iter_mut().for_each(|c| c.best = 120.0);
    f.update(&t, &s);
    (t.time, t.cars[1].best, t.cars[2].best) = (1.0, 100.0, 110.0);
    f.update(&t, &s);
    assert_eq!([0, 1, 2].map(|id| f.has(id)), [false, true, true]);
    (t.time, t.cars[1].lap) = (2.0, 6);
    f.update(&t, &s);
    assert!(f.has(1), "o tempo saiu antes da linha: vale a volta que começa agora");
    t.cars[2].in_world = false;
    f.update(&t, &s);
    assert_eq!([0, 1, 2].map(|id| f.has(id)), [false, true, false]);
}

#[test]
fn volta_mais_rapida_feita_enquanto_eu_nao_via_nao_conta() {
    let (mut f, mut s) = (Fastest::default(), session(2));
    let drivers = std::mem::take(&mut s.cars);
    let mut t = frame(&[0.1, 0.1]);
    f.update(&t, &s);
    (s.cars, t.time) = (drivers, 0.1);
    f.update(&t, &s);
    assert!(!f.has(0), "a lista de pilotos chegou depois do primeiro quadro");
    (t.time, t.cars[1].best) = (300.0, 90.0);
    f.update(&t, &s);
    assert!(!f.has(1), "eu estava na garagem quando ele fez o tempo");
    (t.time, t.cars[0].in_world, t.cars[0].best) = (300.1, false, -1.0);
    f.update(&t, &s);
    (t.time, t.cars[0].in_world, t.cars[0].best) = (300.2, true, 80.0);
    f.update(&t, &s);
    assert!(!f.has(0), "ele saiu da garagem com um tempo antigo");
    (t.time, t.cars[1].best) = (300.3, 79.0);
    f.update(&t, &s);
    assert!(f.has(1));
}
