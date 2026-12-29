//! HUD para iRacing: ícone na bandeja e uma janela transparente que só existe na tela enquanto você está no carro.
#![windows_subsystem = "windows"]
mod blocks;
mod demo;
mod gpu;
mod hud;
mod layout;
mod logic;
mod telemetry;

use blocks::{BLOCKS, BOLD, GOOD, TEXT, WHITE};
use gpu::{Align, Gpu, Rect, rect};
use hud::Hud;
use layout::{Layout, Place};
use std::{cell::RefCell, collections::HashSet, fs, io::Write, panic, path::PathBuf, sync::Mutex, time::{Duration, Instant}};
use telemetry::Telemetry;
use windows::{
    Win32::{
        Foundation::*,
        System::{LibraryLoader::GetModuleHandleW, SystemInformation::GetLocalTime, Threading::CreateMutexW},
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
    core::{PCWSTR, Result, w},
};

const TRAY: u32 = WM_APP + 1;
const HOTKEY: i32 = 1;
const EDIT_W: f32 = 460.0;
const EDIT_H: f32 = 216.0;

// ---------- arquivos ----------
/// %APPDATA%\HUD iRacing
fn data_dir() -> PathBuf {
    let dir = PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("HUD iRacing");
    let _ = fs::create_dir_all(&dir);
    dir
}

/// Cada erro uma vez só: o ciclo roda 60 vezes por segundo.
pub fn log(text: &str) {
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

#[derive(Clone, Copy)]
enum Action {
    Toggle(usize),
    Reset,
    Quit,
    Done,
}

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
    mode: Mode,
    drag: Option<(usize, f32, f32)>,
    record: Option<fs::File>,
    hotkey: bool,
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
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(window_proc), hInstance: instance, lpszClassName: w!("HudIracing"), hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() });
            let style = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT;
            let hwnd = CreateWindowExW(style, w!("HudIracing"), w!("HUD iRacing"), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance), None)?;
            SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)?;
            let hotkey = RegisterHotKey(Some(hwnd), HOTKEY, MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, b'H' as u32).is_ok();
            let app = Self {
                hwnd, icon, hotkey, demo,
                gpu: None,
                size: (0, 0),
                scale: 1.0,
                layout: Layout::load(data_dir().join("layout.txt")),
                telemetry: Telemetry::new(),
                live: Hud::default(),
                fake: Hud::default(),
                fake_session: demo::session(),
                seen: None,
                edit: false,
                mode: Mode::Idle,
                drag: None,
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
            szTip: wide("HUD iRacing"),
            szInfoTitle: wide("HUD iRacing ligado"),
            szInfo: wide("Fica aqui na bandeja e aparece quando você entrar no carro."),
            ..Default::default()
        };
        if !unsafe { Shell_NotifyIconW(what, &data) }.as_bool() && what == NIM_ADD {
            log("O Windows não aceitou o ícone da bandeja");
        }
    }

    fn menu(&mut self) -> Result<()> {
        unsafe {
            let menu = CreatePopupMenu()?;
            AppendMenuW(menu, MF_STRING, 1, if self.hotkey { w!("Settings\tCtrl+Shift+H") } else { w!("Settings") })?;
            AppendMenuW(menu, MF_STRING, 2, w!("Fechar"))?;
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
        (self.edit, self.drag) = (on, None);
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
    fn editor(&self) -> (Rect, Vec<(Rect, Action)>) {
        let (w, h) = self.screen();
        let p = rect((w - EDIT_W) / 2.0, h * 0.58, EDIT_W, EDIT_H);
        let mut items: Vec<_> = (0..BLOCKS.len())
            .map(|i| (rect(p.x + 18.0 + (i % 3) as f32 * 142.0, p.y + 72.0 + (i / 3) as f32 * 28.0, 140.0, 26.0), Action::Toggle(i)))
            .collect();
        let y = p.y + EDIT_H - 50.0;
        items.extend([
            (rect(p.x + 18.0, y, 170.0, 36.0), Action::Reset),
            (rect(p.x + 196.0, y, 130.0, 36.0), Action::Quit),
            (rect(p.x + 334.0, y, 108.0, 36.0), Action::Done),
        ]);
        (p, items)
    }

    fn act(&mut self, action: Action) {
        match action {
            Action::Toggle(i) => {
                let p = self.layout.place(i, self.screen());
                self.layout.set(i, Place { visible: !p.visible, ..p });
                self.layout.save();
            }
            Action::Reset => {
                self.layout.reset();
                self.layout.save();
            }
            Action::Quit => self.quit = true,
            Action::Done => self.set_edit(false),
        }
    }

    fn block_at(&self, at: (f32, f32)) -> Option<usize> {
        (0..BLOCKS.len()).rev().find(|&i| self.layout.place(i, self.screen()).visible && self.layout.area(i, self.screen()).has(at))
    }

    fn event(&mut self, msg: u32, w: WPARAM, l: LPARAM) -> Result<()> {
        let at = ((l.0 as i16) as f32 / self.scale, ((l.0 >> 16) as i16) as f32 / self.scale);
        match msg {
            TRAY if matches!(l.0 as u32, WM_LBUTTONUP | WM_RBUTTONUP) => self.menu()?,
            WM_HOTKEY => self.set_edit(!self.edit),
            WM_CLOSE => self.quit = true,
            WM_DISPLAYCHANGE | WM_DPICHANGED if self.mode != Mode::Idle => self.show()?,
            WM_LBUTTONDOWN if self.edit => {
                let (panel, items) = self.editor();
                if let Some((_, action)) = items.into_iter().find(|(r, _)| r.has(at)) {
                    self.act(action);
                } else if !panel.has(at) && let Some(i) = self.block_at(at) {
                    let p = self.layout.place(i, self.screen());
                    self.drag = Some((i, at.0 - p.x, at.1 - p.y));
                    unsafe { SetCapture(self.hwnd) };
                }
            }
            WM_MOUSEMOVE => {
                if let Some((i, dx, dy)) = self.drag {
                    let p = self.layout.place(i, self.screen());
                    self.layout.set(i, Place { x: at.0 - dx, y: at.1 - dy, ..p });
                }
            }
            WM_LBUTTONUP if self.drag.take().is_some() => {
                unsafe { ReleaseCapture()? };
                self.layout.save();
            }
            WM_MOUSEWHEEL if self.edit => {
                // Aqui a posição vem em coordenadas da tela; a janela começa em (0, 0), então são as mesmas.
                if let Some(i) = self.block_at(at) {
                    let p = self.layout.place(i, self.screen());
                    let step = 0.05 * ((w.0 >> 16) as i16).signum() as f32;
                    self.layout.set(i, Place { scale: ((p.scale + step) * 20.0).round().clamp(10.0, 40.0) / 20.0, ..p });
                    self.layout.save();
                }
            }
            _ if msg == taskbar_created() => self.tray(NIM_ADD),
            _ => {}
        }
        Ok(())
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

    fn paint(&self, g: &mut Gpu) -> Result<()> {
        let hud = if self.mode == Mode::Demo { &self.fake } else { &self.live };
        for (i, b) in BLOCKS.iter().enumerate() {
            let p = self.layout.place(i, self.screen());
            if !p.visible {
                continue;
            }
            g.origin(p.x * self.scale, p.y * self.scale, p.scale * self.scale);
            (b.draw)(g, hud)?;
            if self.edit {
                g.outline(rect(-4.0, -4.0, b.w + 8.0, b.h + 8.0), 4.0, 2.0, true, (0xffffff, 0.6));
            }
        }
        if !self.edit {
            return Ok(());
        }
        g.origin(0.0, 0.0, self.scale);
        let (p, items) = self.editor();
        g.fill(p, 14.0, (0x121212, 0.96));
        g.text("Editar o HUD", rect(p.x + 18.0, p.y + 14.0, 400.0, 22.0), BOLD, Align::Left, WHITE)?;
        g.text("Arraste para mover. Roda do mouse muda o tamanho.", rect(p.x + 18.0, p.y + 38.0, 424.0, 22.0), TEXT, Align::Left, WHITE)?;
        for (r, action) in items {
            let (label, main) = match action {
                Action::Toggle(i) => {
                    let on = self.layout.place(i, self.screen()).visible;
                    let mark = rect(r.x, r.y + 5.0, 16.0, 16.0);
                    g.fill(mark, 4.0, if on { GOOD } else { (0x3a3a3a, 1.0) });
                    if on {
                        g.polyline(&[(mark.x + 3.5, mark.y + 8.5), (mark.x + 7.0, mark.y + 12.0), (mark.x + 12.5, mark.y + 4.5)], 2.0, (0x04240a, 1.0))?;
                    } else {
                        g.outline(mark, 4.0, 1.0, false, (0x9a9a9a, 1.0));
                    }
                    g.text(BLOCKS[i].name, rect(r.x + 23.0, r.y, r.w - 23.0, r.h), TEXT, Align::Left, WHITE)?;
                    continue;
                }
                Action::Reset => ("Restaurar posições", false),
                Action::Quit => ("Fechar o HUD", false),
                Action::Done => ("Pronto", true),
            };
            g.fill(r, 8.0, if main { GOOD } else { (0x3a3a3a, 1.0) });
            g.text(label, r, if main { BOLD } else { TEXT }, Align::Center, if main { (0x04240a, 1.0) } else { WHITE })?;
        }
        Ok(())
    }

    /// Diagnóstico do radar (--gravar): o que o jogo disse e o que foi desenhado, quando há alguém perto.
    fn record(&mut self) {
        let (Some(file), r, t) = (&mut self.record, &self.live.radar, &self.live.frame) else { return };
        if r.left + r.right + r.cars.len() > 0 {
            let cars: Vec<String> = r.cars.iter().map(|c| format!("{}:{:.2}:{}", c.id, c.d, c.lane)).collect();
            let _ = writeln!(file, "{:.3};{};{:.2};{:.2};{:.1};{}", t.time, t.spotter, t.dist_ahead, t.dist_behind, t.speed, cars.join(" "));
        }
    }

    /// Um passo do programa. Devolve se chegou quadro novo do jogo.
    fn tick(&mut self) -> Result<bool> {
        let frame = self.telemetry.poll();
        let fresh = frame.is_some();
        if let (Some(t), Some(s)) = (frame, &self.telemetry.session) {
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
        if mode == Mode::Demo {
            self.fake.update(demo::frame(self.started.elapsed().as_secs_f64()), &self.fake_session);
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
        let _single = CreateMutexW(None, false, w!("Local\\HUD iRacing"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
        match App::new(arg("--demo"), arg("--gravar")) {
            Ok(mut app) => app.run(),
            Err(e) => log(&format!("Não abriu: {e}")),
        }
    }
}
