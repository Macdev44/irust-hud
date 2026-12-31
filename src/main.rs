//! HUD para iRacing: ícone na bandeja e uma janela transparente que só existe na tela enquanto você está no carro.
#![windows_subsystem = "windows"]
mod blocks;
mod damage;
mod demo;
mod gpu;
mod hud;
mod lang;
mod layout;
mod logic;
mod options;
mod pit;
mod replay;
mod style;
mod telemetry;
mod track;

use blocks::{BLOCKS, Block};
use gpu::{Align, Font, Gpu, Rect, rect};
use hud::Hud;
use lang::LANGS;
use layout::{Layout, Place};
use options::Opt;
use std::{cell::RefCell, collections::HashSet, fs, io::Write, panic, path::PathBuf, sync::Mutex, time::{Duration, Instant}};
use style::{BOLD, DIM, GOOD, SMALL, SOFT, STEPPER, TEXT, WARN, WHITE};
use telemetry::Telemetry;
use windows::{
    Win32::{
        Foundation::*,
        System::{LibraryLoader::GetModuleHandleW, SystemInformation::GetLocalTime, Threading::CreateMutexW},
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
    core::{HSTRING, PCWSTR, Result, w},
};

const TRAY: u32 = WM_APP + 1;
const HOTKEY: i32 = 1;
const MENU_KEYS: [(VIRTUAL_KEY, &str); 4] = [(VK_UP, "↑"), (VK_DOWN, "↓"), (VK_LEFT, "←"), (VK_RIGHT, "→")]; // com Ctrl+Shift, na lista do pit; os números vêm depois de HOTKEY
const EDIT_W: f32 = 604.0;
const EDIT_H: f32 = 548.0;
const SETUP: usize = BLOCKS.len() + 1; // a página dos setups

/// Onde procurar setups. Endereço que acaba em "=" recebe a busca com o carro e a pista; nos outros se escolhe lá.
struct Site {
    name: &'static str,
    url: &'static str,
    free: bool,
    paid: bool,
    team: bool, // feito por uma equipe que assina o que publica; senão, qualquer um publica
}
const SITES: [Site; 6] = [
    Site { name: "VRS", url: "https://vrs.racing/setups", free: true, paid: true, team: true },
    Site { name: "Majors Garage", url: "https://majorsgarage.com/search", free: true, paid: true, team: true },
    Site { name: "Coach Dave", url: "https://coachdaveacademy.com/iracing-setups/", free: false, paid: true, team: true },
    Site { name: "iRacing Forum", url: "https://forums.iracing.com/search?query=", free: true, paid: false, team: false },
    Site { name: "YouTube", url: "https://www.youtube.com/results?search_query=", free: true, paid: true, team: false },
    Site { name: "Google", url: "https://www.google.com/search?q=", free: true, paid: true, team: false },
];

// ---------- arquivos ----------
/// %APPDATA%\iRust
fn data_dir() -> PathBuf {
    folder(PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()))
}

/// Até a 2.1.0 o programa era HUD iRacing: a pasta antiga vira a nova, com tudo dentro. Se o Windows não deixar, segue nela.
fn folder(home: PathBuf) -> PathBuf {
    let (dir, old) = (home.join("iRust"), home.join("HUD iRacing"));
    if !dir.exists() && old.exists() && fs::rename(&old, &dir).is_err() {
        return old;
    }
    let _ = fs::create_dir_all(&dir);
    dir
}

/// Cada erro uma vez só: o ciclo roda 60 vezes por segundo.
pub fn log(text: &str) {
    if cfg!(test) {
        return; // os testes provocam erros de propósito, e o arquivo é o de quem usa o programa
    }
    static SEEN: Mutex<Option<HashSet<String>>> = Mutex::new(None);
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if !seen.get_or_insert_default().insert(text.into()) {
        return;
    }
    let t = unsafe { GetLocalTime() };
    let line = format!("{}-{:02}-{:02} {:02}:{:02}:{:02} {text}\n", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond);
    let _ = fs::OpenOptions::new().create(true).append(true).open(data_dir().join("hud.log")).and_then(|mut f| f.write_all(line.as_bytes()));
}

// ---------- janela ----------
thread_local! {
    // A janela só anota o que chegou; quem trata é o ciclo principal, uma coisa de cada vez.
    static EVENTS: RefCell<Vec<(u32, WPARAM, LPARAM)>> = const { RefCell::new(vec![]) };
}

extern "system" fn window_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize), // o teclado e o volante continuam no jogo
        WM_LBUTTONDOWN | WM_MOUSEMOVE | WM_LBUTTONUP | WM_MOUSEWHEEL | WM_HOTKEY | WM_DISPLAYCHANGE | WM_DPICHANGED | WM_CLOSE | TRAY => {
            EVENTS.with_borrow_mut(|e| e.push((msg, w, l)));
            LRESULT(0)
        }
        _ if msg == taskbar_created() => {
            EVENTS.with_borrow_mut(|e| e.push((msg, w, l)));
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
}

/// Aviso de que o Explorer reiniciou e os ícones da bandeja sumiram.
fn taskbar_created() -> u32 {
    static ID: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *ID.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) })
}

fn wide<const N: usize>(text: &str) -> [u16; N] {
    let mut out = [0; N];
    out.iter_mut().take(N - 1).zip(text.encode_utf16()).for_each(|(o, c)| *o = c);
    out
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Idle,
    Live,
    Demo,
}

/// O que se clica no Settings.
#[derive(Clone, Copy)]
enum Item {
    Page(usize), // 0 = geral, depois os blocos na ordem; nos blocos, com a chave de ligar
    Size,
    Opt(&'static Opt),
    When(&'static Opt), // em que sessão o bloco aparece
    Key(usize),         // o botão de uma tecla da lista do pit
    Language(usize),
    Label(&'static str),
    Note(&'static str),
    Fact(usize), // na página dos setups: carro, pista e se o setup é fixo
    Heads,       // os nomes das colunas dos sites
    Site(usize),
    Reset,
    Quit,
    Done,
}

// ---------- Settings ----------
/// O nome do bloco da página, como as opções o conhecem.
fn page_id(page: usize) -> &'static str {
    match page {
        0 => "all",
        SETUP => "setup",
        i => BLOCKS[i - 1].id,
    }
}

fn page_name(page: usize) -> &'static str {
    let words = lang::t();
    match page {
        0 => words.general,
        SETUP => words.setup,
        i => words.blocks[i - 1],
    }
}

/// À esquerda os blocos, à direita o que se ajusta no escolhido. off: quanto o painel foi arrastado.
fn editor((w, h): (f32, f32), off: (f32, f32), page: usize, playing: bool) -> (Rect, Vec<(Rect, Item)>) {
    let words = lang::t();
    let p = rect((w - EDIT_W) / 2.0 + off.0, (h * 0.47).min(h - EDIT_H - 8.0) + off.1, EDIT_W, EDIT_H);
    let mut items: Vec<_> = (0..=SETUP).map(|i| (rect(p.x + 14.0, p.y + 68.0 + i as f32 * 26.0, 180.0, 25.0), Item::Page(i))).collect();
    let (x, wide, mut y) = (p.x + 216.0, EDIT_W - 216.0 - 18.0, p.y + 98.0);
    let mut row = |item, height: f32| {
        items.push((rect(x, y, wide, height - 2.0), item));
        y += height;
    };
    if page == SETUP {
        if playing {
            (0..3).for_each(|i| row(Item::Fact(i), 24.0));
        } else {
            words.no_session.iter().for_each(|text| row(Item::Note(text), 20.0));
        }
    } else if page > 0 {
        row(Item::Size, 29.0);
    }
    let (when, rest): (Vec<_>, Vec<_>) = options::list(page_id(page)).partition(|o| matches!(o.id, "*.practice" | "*.qualify" | "*.race"));
    for o in rest {
        if o.id != "*.background" || BLOCKS[page - 1].glass {
            row(Item::Opt(o), 29.0);
        }
    }
    if page_id(page) == "pit" {
        (0..4).for_each(|k| row(Item::Key(k), 29.0));
    }
    let foot = |x: f32, w: f32| rect(p.x + x, p.y + EDIT_H - 48.0, w, 32.0);
    let ends = [(foot(14.0, 180.0), Item::Quit), (foot(EDIT_W - 198.0, 180.0), Item::Done), (foot(216.0, 180.0), Item::Reset)];
    if page == SETUP {
        row(Item::Heads, 20.0);
        let (price, trusted) = (options::get("setup.price"), options::on("setup.trusted"));
        let fits = |s: &Site| (price != 1.0 || s.free) && (price != 2.0 || s.paid) && (!trusted || s.team);
        (0..SITES.len()).filter(|i| fits(&SITES[*i])).for_each(|i| row(Item::Site(i), 29.0));
        words.legend.iter().for_each(|text| row(Item::Note(text), 18.0));
        items.extend(&ends[..2]);
        return (p, items);
    }
    row(Item::Label(if page > 0 { words.show_in } else { words.language }), 30.0);
    let y = y;
    let cell = |i: usize, columns: usize| {
        let w = (wide + 6.0) / columns as f32;
        rect(x + (i % columns) as f32 * w, y + (i / columns) as f32 * 34.0, w - 6.0, 28.0)
    };
    items.extend(when.into_iter().enumerate().map(|(i, o)| (cell(i, 3), Item::When(o))));
    if page == 0 {
        items.extend((0..LANGS.len()).map(|i| (cell(i, 2), Item::Language(i))));
    }
    items.extend(ends);
    (p, items)
}

pub fn paint_editor(g: &mut Gpu, screen: (f32, f32), off: (f32, f32), page: usize, layout: &Layout, session: Option<&logic::Session>, waiting: Option<usize>) -> Result<()> {
    let ((p, items), words, id) = (editor(screen, off, page, session.is_some()), lang::t(), page_id(page));
    g.glass = 1.0; // sólido: aqui se lê com calma
    style::panel(g, p)?;
    g.fill(rect(p.x + 8.0, p.y + 62.0, 192.0, 428.0), 5.0, (0, 0.28))?;
    g.text(words.edit, rect(p.x + 18.0, p.y + 10.0, EDIT_W - 36.0, 24.0), BOLD, Align::Left, WHITE)?;
    g.text(words.hint, rect(p.x + 18.0, p.y + 32.0, EDIT_W - 36.0, 22.0), SMALL, Align::Left, DIM)?;
    g.text(page_name(page), rect(p.x + 216.0, p.y + 66.0, 300.0, 28.0), Font(20, 700), Align::Left, WHITE)?;
    for (r, item) in items {
        let name = |g: &mut Gpu, text: &str, room: f32| g.text(text, rect(r.x, r.y, r.w - room - 8.0, r.h), TEXT, Align::Left, SOFT);
        match item {
            Item::Page(i) => {
                if i == page {
                    style::raised(g, r, 4.0)?;
                }
                let block = (1..SETUP).contains(&i);
                let on = !block || layout.place(i - 1, screen).visible;
                let inside = rect(r.x + 9.0, r.y, r.w - 16.0, r.h);
                g.text(page_name(i), rect(inside.x, r.y, inside.w - if block { 38.0 } else { 0.0 }, r.h), if i == page { BOLD } else { TEXT }, Align::Left, if on { WHITE } else { DIM })?;
                if block {
                    style::switch(g, inside, on)?;
                }
            }
            Item::Size => {
                let scale = layout.place(page - 1, screen).scale;
                name(g, words.size, STEPPER)?;
                style::stepper(g, r, &format!("{:.0} %", scale * 100.0), [scale > 0.5, scale < 2.0])?;
            }
            Item::Opt(o) if o.is_switch() => {
                name(g, (o.name)(words), 32.0)?;
                style::switch(g, r, options::on(&o.of(id)))?;
            }
            Item::Opt(o) => {
                name(g, (o.name)(words), STEPPER)?;
                style::stepper(g, r, &o.label(id), [-1, 1].map(|by| o.next(id, by).is_some()))?;
            }
            Item::Key(k) => {
                name(g, words.keys[k], STEPPER)?;
                let text = match layout.buttons[k] {
                    _ if waiting == Some(k) => words.press.into(),
                    Some(b) => pit::label(b, words.button),
                    None => format!("Ctrl+Shift+{}", MENU_KEYS[k].1),
                };
                style::key(g, rect(r.x + r.w - STEPPER, r.y + 1.0, STEPPER, r.h - 2.0), &text, waiting == Some(k))?;
            }
            Item::Label(text) => g.text(text, rect(r.x, r.y + 4.0, r.w, r.h - 4.0), TEXT, Align::Left, SOFT)?,
            Item::Note(text) => g.text(text, r, SMALL, Align::Left, DIM)?,
            Item::Fact(i) => {
                let Some(s) = session else { continue };
                let (name, value, c) = match i {
                    0 => (words.car, s.car.as_str(), WHITE),
                    1 => (words.track, s.track.as_str(), WHITE),
                    _ => (words.setup, words.kinds[s.fixed_setup as usize], if s.fixed_setup { WARN } else { GOOD }),
                };
                g.text(name, rect(r.x, r.y, 92.0, r.h), TEXT, Align::Left, SOFT)?;
                g.text(value, rect(r.x + 96.0, r.y, r.w - 96.0, r.h), BOLD, Align::Left, c)?;
            }
            Item::Heads => {
                for (text, cell) in [words.site, words.price, words.trust].into_iter().zip(columns(r)) {
                    g.text(text, cell, SMALL, Align::Left, DIM)?;
                }
            }
            Item::Site(i) => {
                let (s, [name, price, trust]) = (&SITES[i], columns(r));
                style::raised(g, r, 4.0)?;
                g.text(s.name, name, BOLD, Align::Left, WHITE)?;
                let (text, c) = match (s.free, s.paid) {
                    (true, false) => (words.prices[1], GOOD),
                    (false, _) => (words.prices[2], WARN),
                    _ => (words.both, SOFT),
                };
                g.text(text, price, SMALL, Align::Left, c)?;
                g.text(words.trusts[s.team as usize], trust, SMALL, Align::Left, if s.team { GOOD } else { SOFT })?;
            }
            Item::When(o) => style::key(g, r, (o.name)(words), options::on(&o.of(id)))?,
            Item::Language(i) => style::key(g, r, LANGS[i].name, i == lang::now())?,
            Item::Reset => style::key(g, r, if page > 0 { words.restore } else { words.reset }, false)?,
            Item::Quit => style::key(g, r, words.quit, false)?,
            Item::Done => style::key(g, r, words.done, true)?,
        }
    }
    Ok(())
}

fn columns(r: Rect) -> [Rect; 3] {
    [(10.0, 126.0), (142.0, 126.0), (274.0, r.w - 280.0)].map(|(x, w)| rect(r.x + x, r.y, w, r.h))
}

// ---------- programa ----------
struct App {
    hwnd: HWND,
    icon: HICON,
    gpu: Option<Gpu>,
    size: (i32, i32),
    scale: f32, // ampliação do Windows: 1.25 = 125%
    layout: Layout,
    telemetry: Telemetry,
    live: Hud,
    fake: Hud,
    fake_session: logic::Session,
    seen: Option<(Instant, bool)>, // último quadro do jogo e se eu estava no carro
    demo: bool,
    edit: bool,
    page: usize, // página aberta no Settings
    mode: Mode,
    drag: Option<(Option<usize>, f32, f32)>, // o bloco (ou o próprio painel do Settings) e onde o mouse pegou
    guides: [Option<f32>; 2], // com o que o bloco arrastado está alinhado: linha em pé e deitada
    panel: (f32, f32),
    record: Option<fs::File>,
    hotkey: bool,
    menu_keys: bool, // as teclas da lista do pit estão com a gente
    pads: pit::Pads,
    waiting: Option<usize>, // tecla da lista que espera um botão, no Settings
    started: Instant,
    quit: bool,
}

impl App {
    fn new(demo: bool, record: bool) -> Result<Self> {
        unsafe {
            let instance: HINSTANCE = GetModuleHandleW(None)?.into();
            let icon = LoadImageW(Some(instance), PCWSTR(1 as _), IMAGE_ICON, GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON), LR_DEFAULTCOLOR)
                .map(|h| HICON(h.0))
                .or_else(|_| LoadIconW(None, IDI_APPLICATION))?;
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(window_proc), hInstance: instance, lpszClassName: w!("iRust"), hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() });
            let style = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT;
            let hwnd = CreateWindowExW(style, w!("iRust"), w!("iRust"), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance), None)?;
            SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)?;
            let hotkey = RegisterHotKey(Some(hwnd), HOTKEY, MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, b'H' as u32).is_ok();
            let fake_session = demo::session();
            let app = Self {
                hwnd, icon, hotkey, demo,
                gpu: None,
                size: (0, 0),
                scale: 1.0,
                layout: Layout::load(data_dir().join("layout.txt")),
                telemetry: Telemetry::new(),
                live: Hud::new(data_dir().join("maps")),
                fake: Hud::demo(&fake_session),
                fake_session,
                seen: None,
                edit: false,
                page: 0,
                mode: Mode::Idle,
                drag: None,
                guides: [None; 2],
                panel: (0.0, 0.0),
                menu_keys: false,
                pads: pit::Pads::default(),
                waiting: None,
                record: record.then(|| fs::File::create(data_dir().join("radar.csv")).ok()).flatten(),
                started: Instant::now(),
                quit: false,
            };
            app.tray(NIM_ADD);
            Ok(app)
        }
    }

    fn tray(&self, what: NOTIFY_ICON_MESSAGE) {
        let data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_INFO,
            uCallbackMessage: TRAY,
            hIcon: self.icon,
            szTip: wide("iRust"),
            szInfoTitle: wide(lang::t().hello[0]),
            szInfo: wide(lang::t().hello[1]),
            ..Default::default()
        };
        if !unsafe { Shell_NotifyIconW(what, &data) }.as_bool() && what == NIM_ADD {
            log("O Windows não aceitou o ícone da bandeja");
        }
    }

    fn menu(&mut self) -> Result<()> {
        unsafe {
            let menu = CreatePopupMenu()?;
            let words = lang::t();
            AppendMenuW(menu, MF_STRING, 1, &HSTRING::from(format!("{}{}", words.settings, if self.hotkey { "\tCtrl+Shift+H" } else { "" })))?;
            AppendMenuW(menu, MF_STRING, 2, &HSTRING::from(words.close))?;
            let mut at = POINT::default();
            GetCursorPos(&mut at)?;
            let _ = SetForegroundWindow(self.hwnd); // sem isto o menu não fecha ao clicar fora
            match TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, at.x, at.y, None, self.hwnd, None).0 {
                1 => self.set_edit(true),
                2 => self.quit = true,
                _ => {}
            }
            DestroyMenu(menu)
        }
    }

    fn set_edit(&mut self, on: bool) {
        (self.edit, self.drag, self.guides, self.panel, self.waiting) = (on, None, [None; 2], (0.0, 0.0), None);
        // Dirigindo, o clique passa direto para o jogo.
        let through = (WS_EX_LAYERED | WS_EX_TRANSPARENT).0 as isize;
        unsafe {
            let style = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, if on { style & !through } else { style | through });
            let _ = SetLayeredWindowAttributes(self.hwnd, COLORREF(0), 255, LWA_ALPHA); // tirar WS_EX_LAYERED apaga isto
        }
    }

    /// Tamanho da tela nas medidas do HUD.
    fn screen(&self) -> (f32, f32) {
        (self.size.0 as f32 / self.scale, self.size.1 as f32 / self.scale)
    }

    // ---------- Settings ----------
    fn act(&mut self, r: Rect, item: Item, at: (f32, f32)) {
        let (screen, page) = (self.screen(), self.page);
        let from_right = r.x + r.w - at.0;
        let waiting = self.waiting.take(); // qualquer clique desiste de esperar o botão
        let by = if from_right < STEPPER / 2.0 { 1 } else { -1 }; // em qual das setas
        match item {
            Item::Page(i) if (1..SETUP).contains(&i) && from_right < 46.0 => {
                let p = self.layout.place(i - 1, screen);
                self.layout.set(i - 1, Place { visible: !p.visible, ..p });
            }
            Item::Page(i) => self.page = i,
            Item::Size if from_right < STEPPER => self.resize(page - 1, by),
            Item::Opt(o) | Item::When(o) => {
                let id = o.of(page_id(page));
                let value = if o.is_switch() { Some(!options::on(&id) as u8 as f32) } else { o.next(page_id(page), by).filter(|_| from_right < STEPPER) };
                match (value, page.checked_sub(1).filter(|i| *i < BLOCKS.len())) {
                    (Some(v), Some(i)) => self.layout.change(i, screen, |_| options::set(&id, v)),
                    (Some(v), None) => options::set(&id, v),
                    _ => {}
                }
            }
            Item::Language(i) => lang::set(i),
            // Clicar de novo enquanto espera volta para o teclado.
            Item::Key(k) if waiting == Some(k) => self.layout.buttons[k] = None,
            Item::Key(k) => {
                self.waiting = Some(k);
                self.pads.listen();
            }
            Item::Reset if page > 0 => self.layout.restore(page - 1, screen),
            Item::Reset => self.layout.reset(),
            Item::Quit => self.quit = true,
            Item::Done => self.set_edit(false),
            Item::Site(i) => {
                let mut url = SITES[i].url.to_string();
                if url.ends_with('=') {
                    url += &logic::setup_search(self.telemetry.session.as_ref());
                }
                let done = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(url), None, None, SW_SHOWNORMAL) };
                if done.0 as usize <= 32 {
                    log("O Windows não abriu o navegador");
                }
                self.set_edit(false); // o Settings fica por cima de tudo e taparia o navegador
            }
            Item::Size | Item::Label(_) | Item::Note(_) | Item::Fact(_) | Item::Heads => {}
        }
        self.layout.save();
    }

    fn resize(&mut self, i: usize, by: isize) {
        let screen = self.screen();
        let p = self.layout.place(i, screen);
        let scale = (p.scale * 20.0 + by as f32).round().clamp(10.0, 40.0) / 20.0;
        self.layout.change(i, screen, |l| l.set(i, Place { scale, ..p }));
        self.layout.save();
    }

    fn block_at(&self, at: (f32, f32)) -> Option<usize> {
        (0..BLOCKS.len()).rev().find(|&i| self.layout.place(i, self.screen()).visible && self.layout.area(i, self.screen()).has(at))
    }

    fn event(&mut self, msg: u32, w: WPARAM, l: LPARAM) -> Result<()> {
        let at = ((l.0 as i16) as f32 / self.scale, ((l.0 >> 16) as i16) as f32 / self.scale);
        match msg {
            TRAY if matches!(l.0 as u32, WM_LBUTTONUP | WM_RBUTTONUP) => self.menu()?,
            WM_HOTKEY if w.0 as i32 == HOTKEY => self.set_edit(!self.edit),
            WM_HOTKEY => self.menu_key(w.0.wrapping_sub(HOTKEY as usize + 1)),
            WM_CLOSE => self.quit = true,
            WM_DISPLAYCHANGE | WM_DPICHANGED if self.mode != Mode::Idle => self.show()?,
            WM_LBUTTONDOWN if self.edit => {
                let (panel, items) = editor(self.screen(), self.panel, self.page, self.telemetry.session.is_some());
                if let Some((r, item)) = items.into_iter().find(|(r, item)| r.has(at) && !matches!(item, Item::Label(_) | Item::Note(_) | Item::Fact(_) | Item::Heads)) {
                    self.act(r, item, at);
                } else if panel.has(at) {
                    self.drag = Some((None, at.0 - self.panel.0, at.1 - self.panel.1));
                } else if let Some(i) = self.block_at(at) {
                    let p = self.layout.place(i, self.screen());
                    self.page = i + 1;
                    self.drag = Some((Some(i), at.0 - p.x, at.1 - p.y));
                }
                if self.drag.is_some() {
                    unsafe { SetCapture(self.hwnd) };
                }
            }
            WM_MOUSEMOVE => {
                let Some((what, dx, dy)) = self.drag else { return Ok(()) };
                let (x, y) = (at.0 - dx, at.1 - dy);
                match what {
                    Some(i) => {
                        let ((x, y), guides) = self.layout.snap(i, (x, y), self.screen());
                        self.guides = guides;
                        self.layout.set(i, Place { x, y, ..self.layout.place(i, self.screen()) });
                    }
                    None => self.panel = (x, y),
                }
            }
            WM_LBUTTONUP if self.drag.take().is_some() => {
                self.guides = [None; 2];
                unsafe { ReleaseCapture()? };
                self.layout.save();
            }
            WM_MOUSEWHEEL if self.edit => {
                // Aqui a posição vem em coordenadas da tela; a janela começa em (0, 0), então são as mesmas.
                if let Some(i) = self.block_at(at) {
                    self.resize(i, ((w.0 >> 16) as i16).signum() as isize);
                }
            }
            _ if msg == taskbar_created() => self.tray(NIM_ADD),
            _ => {}
        }
        Ok(())
    }

    // ---------- lista do pit ----------
    /// Se as teclas da lista valem agora: só dirigindo de verdade, com o bloco do pit na tela.
    fn can_change_pit(&self) -> bool {
        let pit = BLOCKS.iter().enumerate().any(|(i, b)| b.id == "pit" && self.now(&self.live, b) && self.layout.place(i, self.screen()).visible);
        self.mode == Mode::Live && !self.edit && !self.live.frame.replay && pit && options::on("pit.menu")
    }

    fn menu_key(&mut self, key: usize) {
        if key < MENU_KEYS.len() && self.can_change_pit() {
            self.live.menu_key(key).into_iter().for_each(pit::send);
        }
    }

    /// O atalho vale para o Windows inteiro, então só fica com a gente enquanto serve.
    fn hold_menu_keys(&mut self) {
        let on = self.can_change_pit();
        if on == self.menu_keys {
            return;
        }
        self.menu_keys = on;
        for (id, (key, _)) in (HOTKEY + 1..).zip(MENU_KEYS) {
            unsafe {
                if !on {
                    let _ = UnregisterHotKey(Some(self.hwnd), id);
                } else if RegisterHotKey(Some(self.hwnd), id, MOD_CONTROL | MOD_SHIFT, key.0 as u32).is_err() {
                    log("Outro programa já usa Ctrl+Shift com as setas");
                }
            }
        }
    }

    fn read_buttons(&mut self) {
        if let Some(k) = self.waiting {
            if let Some(b) = self.pads.heard() {
                (self.layout.buttons[k], self.waiting) = (Some(b), None);
                self.layout.save();
            }
        } else if self.can_change_pit() {
            let keys = self.pads.poll(&self.layout.buttons);
            keys.into_iter().for_each(|k| self.menu_key(k));
        }
    }

    // ---------- desenho ----------
    fn show(&mut self) -> Result<()> {
        unsafe {
            self.gpu = None;
            self.size = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
            self.scale = GetDpiForWindow(self.hwnd).max(96) as f32 / 96.0;
            SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, self.size.0, self.size.1, SWP_NOACTIVATE | SWP_SHOWWINDOW)
        }
    }

    fn draw(&mut self) -> Result<()> {
        let mut gpu = match self.gpu.take() {
            Some(g) => g,
            None => Gpu::new(self.hwnd, self.size.0 as u32, self.size.1 as u32)?,
        };
        let mut result = Ok(());
        gpu.frame(self.mode == Mode::Demo, |g| result = self.paint(g))?;
        self.gpu = Some(gpu); // em caso de erro ela é recriada no próximo quadro
        result
    }

    /// Se o bloco aparece nesta sessão. No Settings, até o que está desligado nela, para dar para ajustar.
    fn now(&self, hud: &Hud, b: &Block) -> bool {
        self.edit || (hud.has(b.id) && (hud.kind.is_empty() || options::on(&format!("{}.{}", b.id, hud.kind))))
    }

    fn paint(&self, g: &mut Gpu) -> Result<()> {
        let hud = if self.mode == Mode::Demo { &self.fake } else { &self.live };
        let shown = || (0..BLOCKS.len()).map(|i| (i, &BLOCKS[i], self.layout.place(i, self.screen()))).filter(|(_, b, p)| p.visible && self.now(hud, b));
        let to = |g: &mut Gpu, b: &Block, p: Place| {
            g.origin(p.x * self.scale, p.y * self.scale, p.scale * self.scale);
            g.glass = options::get(&format!("{}.background", b.id)) / 100.0;
            let off = p.x + (b.size)().0 * p.scale / 2.0 - self.screen().0 / 2.0;
            g.side = if off.abs() <= 1.0 { 0.0 } else { off.signum() };
            g.no_fuel = hud.frame.replay && !self.edit;
        };
        g.layer(self.edit, |g| {
            shown().try_for_each(|(_, b, p)| {
                to(g, b, p);
                (b.still)(g, hud)
            })
        })?;
        for (i, b, p) in shown() {
            to(g, b, p);
            (b.live)(g, hud)?;
            if self.edit {
                let ((w, h), open) = ((b.size)(), i + 1 == self.page);
                g.outline(rect(-4.0, -4.0, w + 8.0, h + 8.0), 4.0, 2.0, !open, (0xffffff, if open { 1.0 } else { 0.5 }))?;
            }
        }
        if !self.edit {
            return Ok(());
        }
        g.origin(0.0, 0.0, self.scale);
        let ((w, h), [up, flat]) = (self.screen(), self.guides);
        for (a, b) in up.map(|x| ((x, 0.0), (x, h))).into_iter().chain(flat.map(|y| ((0.0, y), (w, y)))) {
            g.line(a, b, 3.0, (0, 0.35))?;
            g.line(a, b, 1.0, WHITE)?;
        }
        paint_editor(g, self.screen(), self.panel, self.page, &self.layout, self.telemetry.session.as_ref(), self.waiting)
    }

    /// Diagnóstico (--gravar): o que o jogo disse e o que o radar desenhou, quando há alguém perto, e cada batida sentida.
    fn record(&mut self) {
        let (Some(file), r, t) = (&mut self.record, &self.live.radar, &self.live.frame) else { return };
        if let Some((at, (x, y, turn), zone)) = self.live.damage.felt && at == t.time {
            let _ = writeln!(file, "{at:.3};batida;{x:.2};{y:.2};{turn:.2};{zone};{:#x}", t.warnings);
        }
        if r.left + r.right + r.cars.len() > 0 {
            let cars: Vec<String> = r.cars.iter().map(|c| format!("{}:{:.2}:{}:{:.2}", c.id, c.d, c.lane, c.shown)).collect();
            let _ = writeln!(file, "{:.3};{};{:.2};{:.2};{:.1};{}", t.time, t.spotter, t.dist_ahead, t.dist_behind, t.speed, cars.join(" "));
        }
    }

    /// Um passo do programa. Devolve se chegou quadro novo do jogo.
    fn tick(&mut self) -> Result<bool> {
        let frame = self.telemetry.poll();
        let fresh = frame.is_some();
        if let (Some(mut t), Some(s)) = (frame, &self.telemetry.session) {
            t.on_track |= t.replay && options::on("all.replay");
            self.seen = Some((Instant::now(), t.on_track));
            if t.on_track {
                self.live.update(t, s);
                self.record();
            }
        }
        let driving = self.seen.is_some_and(|(at, on_track)| on_track && at.elapsed() < Duration::from_millis(1500));
        let mode = if driving { Mode::Live } else if self.demo || self.edit { Mode::Demo } else { Mode::Idle };
        if mode != self.mode {
            self.mode = mode;
            if mode == Mode::Idle {
                // Fora do carro a janela some de vez e a placa de vídeo fica livre.
                let _ = unsafe { ShowWindow(self.hwnd, SW_HIDE) };
                self.gpu = None;
            } else {
                self.show()?;
            }
        }
        self.hold_menu_keys();
        self.read_buttons();
        if mode == Mode::Demo {
            self.fake.update(demo::frame(demo::clock(self.started.elapsed().as_secs_f64())), &self.fake_session);
        }
        if mode == Mode::Demo || (mode == Mode::Live && (fresh || self.edit)) {
            self.draw()?;
        }
        Ok(fresh)
    }

    fn run(&mut self) {
        while !self.quit {
            let wait = match self.mode {
                Mode::Demo => 1, // quem marca o ritmo é a tela
                _ if self.telemetry.connected() => 100,
                _ => 1000,
            };
            let event = self.telemetry.event().filter(|_| self.mode != Mode::Demo);
            let woke = unsafe { MsgWaitForMultipleObjects(event.as_ref().map(std::slice::from_ref), false, wait, QS_ALLINPUT) };
            let mut msg = MSG::default();
            while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
                unsafe { DispatchMessageW(&msg) };
            }
            for (msg, w, l) in EVENTS.take() {
                self.event(msg, w, l).unwrap_or_else(|e| log(&format!("Janela: {e}")));
            }
            let fresh = self.tick().unwrap_or_else(|e| {
                log(&format!("Desenho: {e}"));
                std::thread::sleep(Duration::from_millis(200)); // placa de vídeo reiniciando, por exemplo
                true
            });
            if event.is_some() && woke == WAIT_OBJECT_0 && !fresh {
                std::thread::sleep(Duration::from_millis(2)); // sinal sem novidade não pode virar 100% de processador
            }
        }
        self.tray(NIM_DELETE);
    }
}

fn main() {
    panic::set_hook(Box::new(|info| log(&format!("Erro interno: {info}"))));
    let arg = |name: &str| std::env::args().any(|a| a == name);
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _single = CreateMutexW(None, false, w!("Local\\HUD iRacing")); // o nome antigo: assim a versão antiga e esta não abrem juntas
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
        match App::new(arg("--demo"), arg("--gravar")) {
            Ok(mut app) => app.run(),
            Err(e) => log(&format!("Não abriu: {e}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pasta_do_nome_antigo_vem_junto() {
        let home = std::env::temp_dir().join("irust-teste-pasta");
        let _ = fs::remove_dir_all(&home);
        let (new, old, saved) = (home.join("iRust"), home.join("HUD iRacing"), |dir: &PathBuf| fs::read_to_string(dir.join("layout.txt")).unwrap_or_default());
        fs::create_dir_all(old.join("maps")).unwrap();
        fs::write(old.join("layout.txt"), "radar 1 2 1 1").unwrap();
        fs::write(old.join("maps/353.txt"), "mapa").unwrap();
        assert_eq!(folder(home.clone()), new);
        assert!(saved(&new) == "radar 1 2 1 1" && new.join("maps/353.txt").exists() && !old.exists());
        fs::create_dir_all(&old).unwrap(); // a versão antiga foi aberta de novo: o que está salvo na nova não se perde
        fs::write(old.join("layout.txt"), "outro").unwrap();
        assert_eq!((folder(home.clone()), saved(&new)), (new, "radar 1 2 1 1".into()));
        fs::remove_dir_all(&home).unwrap();
        assert_eq!(folder(home.clone()), home.join("iRust"), "primeira vez");
        assert!(home.join("iRust").is_dir());
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn filtro_dos_setups() {
        let sites = |price, trusted| {
            options::load(&format!("setup.price {price}\nsetup.trusted {trusted}"));
            let (_, items) = editor((1920.0, 1080.0), (0.0, 0.0), SETUP, true);
            items.into_iter().filter_map(|(_, i)| if let Item::Site(i) = i { Some(SITES[i].name) } else { None }).collect::<Vec<_>>()
        };
        assert_eq!(sites(0, 0).len(), SITES.len());
        assert!(sites(1, 0).contains(&"iRacing Forum") && !sites(1, 0).contains(&"Coach Dave"), "só os que têm grátis");
        assert!(!sites(2, 0).contains(&"iRacing Forum") && sites(2, 0).contains(&"Coach Dave"), "só os que têm pago");
        assert_eq!(sites(1, 1), ["VRS", "Majors Garage"]);
        options::load("");
    }

    #[test]
    fn toda_pagina_cabe_no_settings() {
        for (page, playing) in (0..=SETUP).flat_map(|p| [(p, true), (p, false)]) {
            let (p, items) = editor((1920.0, 1080.0), (0.0, 0.0), page, playing);
            for (n, (r, _)) in items.iter().enumerate() {
                assert!(r.y >= p.y && r.y + r.h <= p.y + p.h && r.x >= p.x && r.x + r.w <= p.x + p.w, "página {page}: item {n} para fora");
                let over = |o: &Rect| r.x < o.x + o.w && o.x < r.x + r.w && r.y < o.y + o.h && o.y < r.y + r.h;
                assert!(!items[n + 1..].iter().any(|(o, _)| over(o)), "página {page}: item {n} em cima de outro");
            }
        }
    }
}
