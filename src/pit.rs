//! Mudar o pit stop de dentro do carro: o que cada linha da lista faz, o aviso oficial que o iRacing aceita de outros
//! programas, e os botões do controle ou do volante que mandam nela.
use crate::logic::Stop;
use std::time::{Duration, Instant};
use windows::{
    Win32::{Foundation::{LPARAM, WPARAM}, Media::Multimedia::*, UI::{Input::XboxController::*, WindowsAndMessaging::*}},
    core::w,
};

// Stop::flags: os pneus são os quatro primeiros, dianteiro esquerdo, direito, traseiro esquerdo, direito.
pub const TIRES: u32 = 0xf;
pub const FUEL: u32 = 0x10;
pub const VISOR: u32 = 0x20;
pub const FAST: u32 = 0x40;

/// O que cada linha da lista marca, de cima para baixo.
pub const ROWS: [u32; 4] = [FUEL, TIRES, VISOR, FAST];
/// As trocas de pneu mais comuns: nada, os quatro, na frente, atrás, à esquerda, à direita, e um só.
const SETS: [u32; 10] = [0, 15, 3, 12, 5, 10, 1, 2, 4, 8];

/// Os comandos que levam a linha ao valor seguinte ou ao anterior: (número do comando, valor).
pub fn change(row: usize, up: bool, s: &Stop) -> Vec<(u32, u32)> {
    let on = s.flags & ROWS[row] != 0;
    let liters = s.fuel.round().max(0.0) as u32;
    match ROWS[row] {
        FUEL => match (on, up) {
            (false, true) => vec![(2, if liters == 0 { 1 } else { 0 })], // 0 = a quantidade que já estava lá
            (true, true) => vec![(2, liters + 1)],
            (true, false) if liters > 1 => vec![(2, liters - 1)],
            (true, false) => vec![(11, 0)],
            _ => vec![],
        },
        TIRES => {
            let (now, n) = (s.flags & TIRES, SETS.len());
            let at = SETS.iter().position(|x| *x == now).unwrap_or(0);
            let next = SETS[(at + if up { 1 } else { n - 1 }) % n];
            // Não há comando para desmarcar um pneu só: quando sai algum, limpa e marca de novo.
            let clear = now & !next != 0;
            let mark = (0..4).filter(|k| (if clear { next } else { next & !now }) >> k & 1 != 0).map(|k| (3 + k, 0));
            clear.then_some((7, 0)).into_iter().chain(mark).collect()
        }
        _ if on == up => vec![], // mais liga e menos desliga: se alternasse, segurar o botão deixaria a chave ao acaso
        VISOR => vec![(if on { 9 } else { 1 }, 0)],
        _ if !on && s.fast == 0 => vec![], // não sobrou nenhum
        _ => vec![(if on { 10 } else { 8 }, 0)],
    }
}

/// Manda um comando para o iRacing. Só vale com o piloto no carro.
pub fn send((command, value): (u32, u32)) {
    const PIT: u32 = 9;
    if cfg!(test) {
        return; // o aviso vai para o jogo aberto: um teste mudaria o pit stop de verdade
    }
    unsafe {
        let msg = RegisterWindowMessageW(w!("IRSDK_BROADCASTMSG"));
        if let Err(e) = SendNotifyMessageW(HWND_BROADCAST, msg, WPARAM((PIT | command << 16) as usize), LPARAM(value as isize)) {
            crate::log(&format!("O comando do pit não foi enviado: {e}"));
        }
    }
}

// ---------- botões ----------
pub type Button = (u8, u8); // número do controle, e o botão nele
const PADS: u8 = 16; // volantes e outros, pelo caminho antigo do Windows
const XBOX: u8 = PADS; // do 16 ao 19 são controles de Xbox, pelo caminho deles: aceita ligar o controle depois do HUD
const XBOX_NAMES: [&str; 16] = ["↑", "↓", "←", "→", "Start", "Back", "L3", "R3", "LB", "RB", "", "", "A", "B", "X", "Y"];
const ARROWS: u8 = 32; // do 32 em diante são as direções do direcional: cima, direita, baixo, esquerda

pub fn label((pad, button): Button, word: &str) -> String {
    match button.checked_sub(ARROWS) {
        _ if pad >= XBOX => format!("{word} {}", XBOX_NAMES[button as usize % 16]),
        Some(way) => format!("{word} {}", ["↑", "→", "↓", "←"][way as usize % 4]),
        None => format!("{word} {}", button + 1),
    }
}

/// O que está apertado num controle, um bit por botão. None se ele não está ligado.
/// shortcut: o Windows só conta os 32 primeiros botões por este caminho; volante com mais que isso pede Raw Input.
fn pressed(pad: u8) -> Option<u64> {
    if let Some(slot) = pad.checked_sub(XBOX) {
        let mut state = XINPUT_STATE::default();
        return (unsafe { XInputGetState(slot as u32, &mut state) } == 0).then_some(state.Gamepad.wButtons.0 as u64);
    }
    let mut info = JOYINFOEX { dwSize: size_of::<JOYINFOEX>() as u32, dwFlags: (JOY_RETURNBUTTONS | JOY_RETURNPOV) as u32, ..Default::default() };
    (unsafe { joyGetPosEx(pad as u32, &mut info) } == JOYERR_NOERROR).then(|| {
        let (buttons, angle) = (info.dwButtons as u64, info.dwPOV); // em centésimos de grau; solto, passa de 360
        buttons | if angle < 36000 { 1 << (ARROWS as u32 + (angle + 4500) / 9000 % 4) } else { 0 }
    })
}

#[derive(Default)]
pub struct Pads {
    down: [bool; 4],
    again: Option<Instant>, // quando o botão segurado repete
    lost: Option<Instant>,  // o controle sumiu: até quando não procurar por ele
    seen: Vec<(u8, u64)>,   // ao escolher um botão: os controles ligados e o que já estava apertado
}

impl Pads {
    /// Quais das quatro teclas acabaram de ser apertadas. As duas últimas, menos e mais, repetem enquanto seguradas.
    pub fn poll(&mut self, keys: &[Option<Button>; 4]) -> Vec<usize> {
        if keys.iter().all(Option::is_none) || self.lost.is_some_and(|until| Instant::now() < until) {
            return vec![];
        }
        let mut pads: Vec<(u8, Option<u64>)> = vec![];
        for (pad, _) in keys.iter().flatten() {
            if !pads.iter().any(|p| p.0 == *pad) {
                pads.push((*pad, pressed(*pad)));
            }
        }
        self.lost = pads.iter().any(|p| p.1.is_none()).then(|| Instant::now() + Duration::from_secs(2));
        let now = keys.map(|k| k.is_some_and(|(pad, button)| pads.iter().any(|p| p.0 == pad && p.1.unwrap_or(0) >> button & 1 != 0)));
        self.fire(now, Instant::now())
    }

    fn fire(&mut self, now: [bool; 4], at: Instant) -> Vec<usize> {
        let was = std::mem::replace(&mut self.down, now);
        let new: Vec<usize> = (0..4).filter(|k| now[*k] && !was[*k]).collect();
        if !new.is_empty() {
            self.again = Some(at + Duration::from_millis(400));
            return new;
        }
        let held: Vec<usize> = (2..4).filter(|k| now[*k]).collect();
        if held.is_empty() || self.again.is_none_or(|next| at < next) {
            return vec![];
        }
        self.again = Some(at + Duration::from_millis(80));
        held
    }

    /// Começa a esperar o botão que vai ser escolhido.
    pub fn listen(&mut self) {
        self.seen.clear();
        self.find();
    }

    /// Acrescenta os controles ligados há pouco. Os de Xbox aparecem nos dois caminhos; vale o deles, que vem antes.
    fn find(&mut self) {
        for pad in (XBOX..XBOX + 4).chain(0..PADS) {
            if !self.seen.iter().any(|s| s.0 == pad) {
                self.seen.extend(pressed(pad).map(|now| (pad, now)));
            }
        }
        self.lost = Some(Instant::now() + Duration::from_secs(1));
    }

    /// O botão escolhido: o primeiro apertado desde listen.
    pub fn heard(&mut self) -> Option<Button> {
        if self.lost.is_none_or(|next| Instant::now() >= next) {
            self.find();
        }
        for (pad, was) in &mut self.seen {
            let now = pressed(*pad).unwrap_or(0);
            let new = now & !*was;
            *was = now;
            if new != 0 {
                return Some((*pad, new.trailing_zeros() as u8));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// O que o jogo faz com cada comando, pela descrição oficial deles.
    fn apply(s: &mut Stop, (command, value): (u32, u32)) {
        match command {
            1 => s.flags |= VISOR,
            2 => {
                s.flags |= FUEL;
                if value > 0 {
                    s.fuel = value as f64;
                }
            }
            3..=6 => s.flags |= 1 << (command - 3),
            7 => s.flags &= !TIRES,
            8 => s.flags |= FAST,
            9 => s.flags &= !VISOR,
            10 => s.flags &= !FAST,
            11 => s.flags &= !FUEL,
            _ => panic!("comando {command}"),
        }
    }
    fn press(s: &mut Stop, row: usize, up: bool) {
        change(row, up, s).into_iter().for_each(|c| apply(s, c));
    }

    #[test]
    fn combustivel_sobe_desce_e_desmarca() {
        let mut s = Stop { fuel: 2.4, ..Stop::default() };
        press(&mut s, 0, false);
        assert_eq!((s.flags, s.fuel), (0, 2.4), "desmarcado não desce");
        press(&mut s, 0, true);
        assert_eq!((s.flags, s.fuel), (FUEL, 2.4), "marca com a quantidade que já estava");
        press(&mut s, 0, true);
        assert_eq!(s.fuel, 3.0);
        (0..3).for_each(|_| press(&mut s, 0, false));
        assert_eq!((s.flags, s.fuel), (0, 1.0), "abaixo de um litro, desmarca");
        s.fuel = 0.0;
        press(&mut s, 0, true);
        assert_eq!((s.flags, s.fuel), (FUEL, 1.0));
    }

    #[test]
    fn pneus_passam_por_todas_as_trocas_sem_mexer_no_resto() {
        let mut s = Stop { flags: FUEL | VISOR, ..Stop::default() };
        for up in [true, false] {
            let mut seen = vec![];
            for _ in 0..SETS.len() {
                press(&mut s, 1, up);
                assert_eq!(s.flags & !TIRES, FUEL | VISOR);
                seen.push(s.flags & TIRES);
            }
            assert_eq!(s.flags & TIRES, 0, "deu a volta");
            seen.sort();
            assert_eq!(seen, [0, 1, 2, 3, 4, 5, 8, 10, 12, 15]);
        }
        s.flags = 7; // três pneus, escolhidos no próprio jogo
        press(&mut s, 1, true);
        assert_eq!(s.flags, 15);
    }

    #[test]
    fn viseira_e_reparo_rapido_ligam_e_desligam() {
        let mut s = Stop { fast: 1, ..Stop::default() };
        for (row, flag) in [(2, VISOR), (3, FAST)] {
            for (up, flags) in [(false, 0), (true, flag), (true, flag), (false, 0), (false, 0)] {
                press(&mut s, row, up);
                assert_eq!(s.flags, flags, "segurar repete sem mudar de novo");
            }
        }
        s.fast = 0;
        press(&mut s, 3, true);
        assert_eq!(s.flags, 0, "sem reparo rápido sobrando");
        s.flags = FAST;
        press(&mut s, 3, false);
        assert_eq!(s.flags, 0, "mas desmarcar sempre dá");
    }

    #[test]
    fn segurar_repete_so_menos_e_mais() {
        let (mut p, start) = (Pads::default(), Instant::now());
        let mut count = |key: usize| {
            let mut n = 0;
            for ms in (0..1000).step_by(16) {
                n += p.fire(std::array::from_fn(|k| k == key), start + Duration::from_millis(ms)).len();
            }
            p.fire([false; 4], start);
            n
        };
        assert_eq!((count(0), count(1)), (1, 1));
        assert!((8..=10).contains(&count(3)), "um toque, uma pausa e depois uns doze por segundo");
        assert_eq!(label((0, 34), "B"), "B ↓");
        assert_eq!(label((0, 0), "B"), "B 1");
        assert_eq!([0x1, 0x100, 0x1000, 0x8000u32].map(|bit| label((XBOX, bit.trailing_zeros() as u8), "B")), ["B ↑", "B LB", "B A", "B Y"]);
        assert_eq!(pressed(XBOX + 4), None, "só existem quatro");
    }
}
