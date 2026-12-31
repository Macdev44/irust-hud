//! O que se ajusta em cada bloco. Desta lista saem a tela do Settings, o padrão e o que vai para o arquivo.
use crate::lang::{self, Words};
use std::{cell::RefCell, collections::BTreeMap};

pub struct Opt {
    pub id: &'static str, // "bloco.opção"; "*" vale para todos os blocos, "all" para o programa inteiro
    pub name: fn(&Words) -> &'static str,
    kind: Kind,
    start: f32,
}

#[derive(Clone, Copy)]
enum Kind {
    Switch,
    Number(&'static [f32], &'static str), // valores e unidade
    Choice(fn(&'static Words) -> &'static [&'static str]),
}
use Kind::*;

type Name = fn(&Words) -> &'static str;
const fn switch(id: &'static str, name: Name, on: bool) -> Opt {
    Opt { id, name, kind: Switch, start: on as u8 as f32 }
}
const fn number(id: &'static str, name: Name, start: f32, unit: &'static str, values: &'static [f32]) -> Opt {
    Opt { id, name, kind: Number(values, unit), start }
}
const fn choice(id: &'static str, name: Name, start: f32, words: fn(&'static Words) -> &'static [&'static str]) -> Opt {
    Opt { id, name, kind: Choice(words), start }
}

pub static OPTS: &[Opt] = &[
    choice("all.units", |w| w.units, 0.0, |w| &w.systems),
    switch("all.snap", |w| w.snap, true),
    switch("all.replay", |w| w.replay, false),
    number("*.background", |w| w.background, 90.0, "%", &[0.0, 10.0, 20.0, 30.0, 40.0, 50.0, 60.0, 70.0, 80.0, 90.0, 100.0]),
    switch("*.practice", |w| w.sessions[1], true),
    switch("*.qualify", |w| w.sessions[4], true),
    switch("*.race", |w| w.sessions[0], true),
    number("radar.range", |w| w.range, 12.0, "m", &[8.0, 10.0, 12.0, 15.0, 20.0, 30.0, 40.0]),
    switch("radar.alert", |w| w.alert, true),
    switch("radar.ahead", |w| w.ahead, true),
    number("standings.shown", |w| w.shown, 7.0, "", &[3.0, 5.0, 7.0, 9.0, 11.0, 15.0]),
    switch("standings.gained", |w| w.gained, true),
    switch("standings.gap", |w| w.gaps, true),
    choice("standings.leader", |w| w.gap_to, 0.0, |w| &w.whom),
    switch("standings.time", |w| w.lap_time, true),
    switch("standings.ir", |_| "iRating", false),
    choice("delta.versus", |w| w.versus, 0.0, |w| &w.compare),
    number("delta.full", |w| w.full, 1.0, "s", &[0.5, 1.0, 2.0, 3.0]),
    number("delta.decimals", |w| w.decimals, 2.0, "", &[1.0, 2.0, 3.0]),
    choice("delta.number", |w| w.number, 0.0, |w| &w.spots),
    choice("delta.length", |w| w.length, 1.0, |w| &w.sizes),
    switch("times.last", |w| w.last, true),
    switch("times.best", |w| w.best, true),
    switch("times.sectors", |w| w.sectors, true),
    number("relative.side", |w| w.each_side, 3.0, "", &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]),
    switch("relative.ir", |_| "iRating", true),
    switch("relative.last", |w| w.lap_time, false),
    switch("relative.pit", |w| w.in_pit, true),
    switch("pedals.graph", |w| w.graph, true),
    number("pedals.span", |w| w.span, 3.0, "s", &[3.0, 6.0, 9.0]),
    switch("pedals.clutch", |w| w.clutch, false),
    choice("cluster.shape", |w| w.shape, 0.0, |w| &w.shapes),
    switch("cluster.lights", |w| w.lights, true),
    switch("cluster.red", |w| w.red, true),
    switch("cluster.fuel", |w| w.blocks[8], true),
    choice("map.line", |w| w.line, 1.0, |w| &w.sizes),
    choice("map.cars", |w| w.cars, 1.0, |w| &w.sizes),
    switch("map.numbers", |w| w.numbers, false),
    switch("map.pit", |w| w.in_pit, true),
    switch("fuel.table", |w| w.table, true),
    number("fuel.margin", |w| w.margin, 0.0, "", &[0.0, 0.5, 1.0, 2.0, 3.0]),
    number("laps.shown", |w| w.laps_shown, 6.0, "", &[3.0, 6.0, 10.0]),
    switch("laps.incidents", |w| w.incidents, true),
    switch("weather.wind", |w| w.wind, true),
    switch("session.clock", |w| w.clock, true),
    switch("session.field", |w| w.field, true),
    switch("pit.limiter", |w| w.limit, true),
    switch("pit.box", |w| w.your_box, true),
    number("pit.near", |w| w.near, 500.0, "m", &[0.0, 200.0, 300.0, 500.0, 750.0, 1000.0, 2000.0]),
    switch("pit.menu", |w| w.menu, true),
    switch("damage.intact", |w| w.intact, true),
    choice("setup.price", |w| w.price, 0.0, |w| &w.prices),
    switch("setup.trusted", |w| w.trusted, false),
];

thread_local!(static CHANGED: RefCell<BTreeMap<String, f32>> = const { RefCell::new(BTreeMap::new()) }); // só o que não está no padrão

fn find(id: &str) -> Option<&'static Opt> {
    let what = id.split_once('.')?.1;
    OPTS.iter().find(|o| o.id == id || o.id.strip_prefix("*.") == Some(what))
}

pub fn get(id: &str) -> f32 {
    CHANGED.with_borrow(|c| c.get(id).copied()).or_else(|| Some(find(id)?.start)).unwrap_or_else(|| panic!("não existe a opção {id}"))
}
pub fn on(id: &str) -> bool {
    get(id) != 0.0
}

/// Valor fora da lista (arquivo editado à mão, opção que não existe mais) é ignorado.
pub fn set(id: &str, value: f32) {
    let Some(o) = find(id).filter(|o| o.values().contains(&value)) else { return };
    CHANGED.with_borrow_mut(|c| if value == o.start { c.remove(id) } else { c.insert(id.into(), value) });
}

impl Opt {
    /// O nome completo da opção neste bloco.
    pub fn of(&self, block: &str) -> String {
        self.id.replace('*', block)
    }

    pub fn is_switch(&self) -> bool {
        matches!(self.kind, Switch)
    }

    pub fn values(&self) -> &'static [f32] {
        const INDEX: &[f32] = &[0.0, 1.0, 2.0, 3.0];
        match self.kind {
            Switch => &INDEX[..2],
            Number(values, _) => values,
            Choice(words) => &INDEX[..words(lang::t()).len()],
        }
    }

    /// O valor anterior (-1) ou o seguinte (1), se houver.
    pub fn next(&self, block: &str, by: isize) -> Option<f32> {
        let at = self.values().iter().position(|v| *v == get(&self.of(block)))?;
        self.values().get(at.checked_add_signed(by)?).copied()
    }

    pub fn label(&self, block: &str) -> String {
        let value = get(&self.of(block));
        match self.kind {
            Choice(words) => words(lang::t())[value as usize].into(),
            Number(_, unit) => format!("{value} {unit}").trim_end().into(),
            Switch => String::new(),
        }
    }
}

/// As opções de um bloco. As de todos os blocos vêm primeiro.
pub fn list(block: &str) -> impl Iterator<Item = &'static Opt> {
    OPTS.iter().filter(move |o| o.id.split_once('.').is_some_and(|(b, _)| b == block || (b == "*" && !matches!(block, "all" | "setup"))))
}

pub fn reset(block: &str) {
    CHANGED.with_borrow_mut(|c| c.retain(|id, _| id.split_once('.').is_none_or(|(b, _)| b != block)));
}

/// Uma linha por opção mudada: "radar.range 30".
pub fn save() -> String {
    CHANGED.with_borrow(|c| c.iter().map(|(id, v)| format!("{id} {v}\n")).collect())
}
pub fn load(text: &str) {
    CHANGED.with_borrow_mut(BTreeMap::clear);
    for (id, value) in text.lines().filter_map(|l| l.split_once(' ')) {
        if let Ok(value) = value.trim().parse() {
            set(id, value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::BLOCKS;

    #[test]
    fn a_lista_esta_coerente() {
        for (i, o) in OPTS.iter().enumerate() {
            let block = o.id.split_once('.').unwrap().0;
            assert!(matches!(block, "*" | "all" | "setup") || BLOCKS.iter().any(|b| b.id == block), "{} é de um bloco que não existe", o.id);
            assert!(o.values().contains(&o.start), "o padrão de {} não está entre os valores", o.id);
            assert!(OPTS.iter().skip(i + 1).all(|x| x.id != o.id), "{} repetida", o.id);
        }
        assert!(BLOCKS.iter().all(|b| list(b.id).count() > 4), "todo bloco tem algo só dele para ajustar");
    }

    #[test]
    fn muda_guarda_e_recupera() {
        load("");
        assert_eq!((get("radar.range"), get("delta.background"), on("map.race")), (12.0, 90.0, true));
        set("radar.range", 40.0);
        set("map.race", 0.0);
        set("delta.background", 0.0);
        let text = save();
        assert_eq!(text, "delta.background 0\nmap.race 0\nradar.range 40\n");
        load("");
        assert!(on("map.race") && save().is_empty());
        load(&text);
        assert_eq!((get("radar.range"), get("delta.background"), on("map.race"), on("radar.race")), (40.0, 0.0, false, true));
        reset("radar");
        assert_eq!(save(), "delta.background 0\nmap.race 0\n", "restaurar um bloco não mexe nos outros");
        load("radar 760 194 1 1\nradar.range 33\nradar.nada 1\nradar.range NaN\nradar.range\nlanguage pt\n");
        assert_eq!(save(), "", "lixo e o arquivo da versão 2.0 valem o padrão");
    }

    #[test]
    fn passo_para_nos_extremos() {
        load("radar.range 40");
        let o = find("radar.range").unwrap();
        assert_eq!((o.next("radar", 1), o.next("radar", -1), o.label("radar")), (None, Some(30.0), "40 m".into()));
        load("radar.range 8");
        assert_eq!(o.next("radar", -1), None);
        load("");
    }
}
