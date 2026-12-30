//! Desenho direto na placa de vídeo: Direct2D numa superfície transparente que o próprio Windows compõe por cima do jogo.
use std::{collections::HashMap, time::{Duration, Instant}};
use windows::{
    Win32::{
        Foundation::{HMODULE, HWND},
        Graphics::{
            Direct2D::{Common::*, *},
            Direct3D::*,
            Direct3D11::*,
            DirectComposition::*,
            DirectWrite::*,
            Dxgi::{Common::*, *},
        },
    },
    core::{HSTRING, Interface, Result},
};
use windows_numerics::{Matrix3x2, Vector2};

#[derive(Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
pub const fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}
impl Rect {
    pub fn has(&self, (x, y): (f32, f32)) -> bool {
        (self.x..self.x + self.w).contains(&x) && (self.y..self.y + self.h).contains(&y)
    }
    fn d2d(&self) -> D2D_RECT_F {
        D2D_RECT_F { left: self.x, top: self.y, right: self.x + self.w, bottom: self.y + self.h }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// Tamanho e peso da letra.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Font(pub u16, pub u16);

pub type Color = (u32, f32); // 0xRRGGBB e opacidade

/// Cor lisa, ou degradê de cima para baixo na área do desenho.
#[derive(Clone, Copy)]
pub enum Paint {
    Flat(Color),
    Down(Color, Color),
}
impl From<Color> for Paint {
    fn from(c: Color) -> Self {
        Paint::Flat(c)
    }
}
impl From<(Color, Color)> for Paint {
    fn from((top, bottom): (Color, Color)) -> Self {
        Paint::Down(top, bottom)
    }
}

fn color((rgb, a): Color) -> D2D1_COLOR_F {
    let c = |shift: u32| (rgb >> shift & 255) as f32 / 255.0;
    D2D1_COLOR_F { r: c(16), g: c(8), b: c(0), a }
}
fn v(x: f32, y: f32) -> Vector2 {
    Vector2 { x, y }
}

const DRIVER: D3D_DRIVER_TYPE = if cfg!(test) { D3D_DRIVER_TYPE_WARP } else { D3D_DRIVER_TYPE_HARDWARE };

pub struct Gpu {
    ctx: ID2D1DeviceContext,
    factory: ID2D1Factory,
    swap: IDXGISwapChain1,
    screen: ID2D1Bitmap1,
    layer: ID2D1Bitmap1, // o que muda devagar, já desenhado
    layer_at: Option<Instant>,
    _composition: (IDCompositionDevice, IDCompositionTarget, IDCompositionVisual),
    brush: ID2D1SolidColorBrush,
    downs: HashMap<[u32; 4], ID2D1LinearGradientBrush>,
    glows: HashMap<u32, ID2D1RadialGradientBrush>,
    dash: ID2D1StrokeStyle,
    round: ID2D1StrokeStyle,
    write: IDWriteFactory6,
    fonts: IDWriteFontCollection2,
    digits: IDWriteTypography,
    lang: usize,
    formats: HashMap<(Font, Align), IDWriteTextFormat3>,
    layouts: HashMap<(String, Font, Align, u32), IDWriteTextLayout>,
    pub glass: f32, // opacidade do fundo dos painéis, 0 a 1
    pub side: f32, // em que metade da tela o bloco está: -1 = esquerda, 0 = no meio exato, 1 = direita
    pub no_fuel: bool, // em replay o combustível não vem
    #[cfg(test)]
    pub cut: Vec<String>, // textos que não couberam
}

impl Gpu {
    pub fn new(hwnd: HWND, width: u32, height: u32) -> Result<Self> {
        unsafe {
            let mut d3d = None;
            D3D11CreateDevice(None, DRIVER, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut d3d), None, None)?;
            let dxgi: IDXGIDevice = d3d.unwrap().cast()?;
            let swap = dxgi.GetAdapter()?.GetParent::<IDXGIFactory2>()?.CreateSwapChainForComposition(&dxgi, &DXGI_SWAP_CHAIN_DESC1 {
                Width: width,
                Height: height,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                ..Default::default()
            }, None)?;
            let composition: IDCompositionDevice = DCompositionCreateDevice(&dxgi)?;
            let (target, visual) = (composition.CreateTargetForHwnd(hwnd, true)?, composition.CreateVisual()?);
            visual.SetContent(&swap)?;
            target.SetRoot(&visual)?;
            composition.Commit()?;

            let ctx = D2D1CreateDevice(&dxgi, None)?.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            ctx.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE); // ClearType não funciona sobre fundo transparente
            let pixels = |options| D2D1_BITMAP_PROPERTIES1 { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, bitmapOptions: options, ..Default::default() };
            let screen = ctx.CreateBitmapFromDxgiSurface(&swap.GetBuffer::<IDXGISurface>(0)?, Some(&pixels(D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW)))?;
            let layer = ctx.CreateBitmap(D2D_SIZE_U { width, height }, None, 0, &pixels(D2D1_BITMAP_OPTIONS_TARGET))?;
            let factory = ctx.GetFactory()?;
            let dash = factory.CreateStrokeStyle(&D2D1_STROKE_STYLE_PROPERTIES { dashStyle: D2D1_DASH_STYLE_DASH, ..Default::default() }, None)?;
            let round = factory.CreateStrokeStyle(&D2D1_STROKE_STYLE_PROPERTIES { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, lineJoin: D2D1_LINE_JOIN_ROUND, miterLimit: 10.0, ..Default::default() }, None)?;
            let write: IDWriteFactory6 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_ISOLATED)?;
            let digits = write.CreateTypography()?;
            digits.AddFontFeature(DWRITE_FONT_FEATURE { nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, parameter: 1 })?;
            Ok(Self {
                brush: ctx.CreateSolidColorBrush(&color((0, 1.0)), None)?,
                fonts: load_font(&write)?,
                _composition: (composition, target, visual),
                ctx, factory, swap, screen, layer, dash, round, write, digits,
                layer_at: None,
                lang: usize::MAX,
                downs: HashMap::new(),
                glows: HashMap::new(),
                formats: HashMap::new(),
                layouts: HashMap::new(),
                glass: 1.0,
                side: 1.0,
                no_fuel: false,
                #[cfg(test)]
                cut: vec![],
            })
        }
    }

    /// Um quadro inteiro. sync espera a tela, para quando nada mais marca o ritmo.
    pub fn frame(&mut self, sync: bool, draw: impl FnOnce(&mut Self)) -> Result<()> {
        unsafe {
            self.ctx.SetTarget(&self.screen);
            self.ctx.BeginDraw();
            self.ctx.Clear(Some(&D2D1_COLOR_F::default()));
            draw(self);
            let drawn = self.ctx.EndDraw(None, None);
            self.ctx.SetTarget(None);
            drawn?;
            self.swap.Present(sync as u32, DXGI_PRESENT(0)).ok()
        }
    }

    /// Uma camada que só é refeita 10 vezes por segundo (ou agora, com now) e copiada pronta nos outros quadros.
    pub fn layer(&mut self, now: bool, draw: impl FnOnce(&mut Self) -> Result<()>) -> Result<()> {
        let mut result = Ok(());
        if now || self.layer_at.is_none_or(|at| at.elapsed() >= Duration::from_millis(100)) {
            self.layer_at = Some(Instant::now());
            unsafe {
                self.ctx.SetTarget(&self.layer);
                self.ctx.Clear(Some(&D2D1_COLOR_F::default()));
                result = draw(self);
                self.ctx.SetTarget(&self.screen);
            }
        }
        self.origin(0.0, 0.0, 1.0);
        unsafe { self.ctx.DrawBitmap(&self.layer, None, 1.0, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None) };
        result
    }

    /// Daqui em diante, desenha a partir de (x, y) com este tamanho.
    pub fn origin(&self, x: f32, y: f32, scale: f32) {
        unsafe { self.ctx.SetTransform(&Matrix3x2 { m11: scale, m12: 0.0, m21: 0.0, m22: scale, m31: x, m32: y }) }
    }

    /// Desenha só o que cai dentro de r.
    pub fn clip(&mut self, r: Rect, draw: impl FnOnce(&mut Self) -> Result<()>) -> Result<()> {
        unsafe { self.ctx.PushAxisAlignedClip(&r.d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
        let result = draw(self);
        unsafe { self.ctx.PopAxisAlignedClip() };
        result
    }

    fn stops(&self, stops: &[(f32, Color)]) -> Result<ID2D1GradientStopCollection> {
        let stops: Vec<_> = stops.iter().map(|(position, c)| D2D1_GRADIENT_STOP { position: *position, color: color(*c) }).collect();
        unsafe { self.ctx.cast::<ID2D1RenderTarget>()?.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) }
    }

    /// O pincel para pintar r. Os degradês ficam guardados: criar um a cada desenho custa caro.
    fn ink(&mut self, paint: Paint, r: Rect) -> Result<ID2D1Brush> {
        let (a, b) = match paint {
            Paint::Flat(c) => {
                unsafe { self.brush.SetColor(&color(c)) };
                return Ok(self.brush.clone().into());
            }
            Paint::Down(a, b) => (a, b),
        };
        let key = [a.0, a.1.to_bits(), b.0, b.1.to_bits()];
        if !self.downs.contains_key(&key) {
            if self.downs.len() > 200 {
                self.downs.clear();
            }
            let stops = self.stops(&[(0.0, a), (1.0, b)])?;
            self.downs.insert(key, unsafe { self.ctx.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES::default(), None, &stops)? });
        }
        let brush = self.downs[&key].clone();
        unsafe {
            brush.SetStartPoint(v(r.x, r.y));
            brush.SetEndPoint(v(r.x, r.y + r.h));
        }
        Ok(brush.into())
    }

    pub fn fill(&mut self, r: Rect, radius: f32, paint: impl Into<Paint>) -> Result<()> {
        let ink = self.ink(paint.into(), r)?;
        unsafe { self.ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: radius, radiusY: radius }, &ink) };
        Ok(())
    }

    pub fn outline(&mut self, r: Rect, radius: f32, width: f32, dashed: bool, paint: impl Into<Paint>) -> Result<()> {
        let ink = self.ink(paint.into(), r)?;
        unsafe { self.ctx.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: radius, radiusY: radius }, &ink, width, dashed.then_some(&self.dash)) };
        Ok(())
    }

    pub fn dot(&mut self, x: f32, y: f32, radius: f32, paint: impl Into<Paint>) -> Result<()> {
        let ink = self.ink(paint.into(), rect(x - radius, y - radius, radius * 2.0, radius * 2.0))?;
        unsafe { self.ctx.FillEllipse(&D2D1_ELLIPSE { point: v(x, y), radiusX: radius, radiusY: radius }, &ink) };
        Ok(())
    }

    /// Luz oval que ocupa r: forte no centro, some na borda.
    pub fn glow(&mut self, r: Rect, (rgb, a): Color) -> Result<()> {
        if !self.glows.contains_key(&rgb) {
            let stops = self.stops(&[(0.0, (rgb, 1.0)), (0.35, (rgb, 0.8)), (1.0, (rgb, 0.0))])?;
            self.glows.insert(rgb, unsafe { self.ctx.CreateRadialGradientBrush(&D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES::default(), None, &stops)? });
        }
        let brush = &self.glows[&rgb];
        unsafe {
            brush.SetCenter(v(r.x + r.w / 2.0, r.y + r.h / 2.0));
            brush.SetRadiusX(r.w / 2.0);
            brush.SetRadiusY(r.h / 2.0);
            brush.SetOpacity(a);
            self.ctx.FillRectangle(&r.d2d(), brush);
        }
        Ok(())
    }

    /// Um risco reto, sem criar geometria.
    pub fn line(&mut self, a: (f32, f32), b: (f32, f32), width: f32, c: Color) -> Result<()> {
        let ink = self.ink(c.into(), rect(0.0, 0.0, 0.0, 0.0))?;
        unsafe { self.ctx.DrawLine(v(a.0, a.1), v(b.0, b.1), &ink, width, &self.round) };
        Ok(())
    }

    pub fn polyline(&mut self, points: &[(f32, f32)], width: f32, c: Color) -> Result<()> {
        self.lines(points, false, &[(width, c)])
    }

    /// Uma linha riscada várias vezes, da mais larga para a mais fina.
    pub fn lines(&mut self, points: &[(f32, f32)], closed: bool, strokes: &[(f32, Color)]) -> Result<()> {
        let Some(g) = self.points(points, if closed { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN })? else { return Ok(()) };
        for &(width, c) in strokes {
            let ink = self.ink(c.into(), rect(0.0, 0.0, 0.0, 0.0))?;
            unsafe { self.ctx.DrawGeometry(&g, &ink, width, &self.round) };
        }
        Ok(())
    }

    /// Área cercada pelos pontos. r é onde o degradê começa e termina.
    pub fn polygon(&mut self, points: &[(f32, f32)], r: Rect, paint: impl Into<Paint>) -> Result<()> {
        let Some(g) = self.points(points, D2D1_FIGURE_END_CLOSED)? else { return Ok(()) };
        let ink = self.ink(paint.into(), r)?;
        unsafe { self.ctx.FillGeometry(&g, &ink, None) };
        Ok(())
    }

    fn points(&self, points: &[(f32, f32)], end: D2D1_FIGURE_END) -> Result<Option<ID2D1PathGeometry>> {
        let [first, rest @ ..] = points else { return Ok(None) };
        if rest.is_empty() {
            return Ok(None); // o Direct2D quebra com uma lista vazia
        }
        let rest: Vec<Vector2> = rest.iter().map(|p| v(p.0, p.1)).collect();
        self.path(*first, end, |s| unsafe { s.AddLines(&rest) }).map(Some)
    }

    /// Anel que enche no sentido horário a partir de baixo.
    pub fn ring(&mut self, (x, y): (f32, f32), radius: f32, part: f32, width: f32, paint: impl Into<Paint>) -> Result<()> {
        let part = part.clamp(0.0, 0.9999); // a volta completa teria começo e fim no mesmo ponto, e não desenha nada
        let (sin, cos) = (part * std::f32::consts::TAU).sin_cos();
        let arc = D2D1_ARC_SEGMENT {
            point: v(x - radius * sin, y + radius * cos),
            size: D2D_SIZE_F { width: radius, height: radius },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
            arcSize: if part > 0.5 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
        };
        let g = self.path((x, y + radius), D2D1_FIGURE_END_OPEN, |s| unsafe { s.AddArc(&arc) })?;
        let ink = self.ink(paint.into(), rect(x - radius, y - radius, radius * 2.0, radius * 2.0))?;
        unsafe { self.ctx.DrawGeometry(&g, &ink, width, None) };
        Ok(())
    }

    fn corners(&self, r: Rect, [tl, tr, br, bl]: [f32; 4]) -> Result<ID2D1PathGeometry> {
        let (x2, y2) = (r.x + r.w, r.y + r.h);
        let corner = |s: &ID2D1GeometrySink, radius: f32, from: (f32, f32), to: (f32, f32)| unsafe {
            s.AddLine(v(from.0, from.1));
            s.AddArc(&D2D1_ARC_SEGMENT { point: v(to.0, to.1), size: D2D_SIZE_F { width: radius, height: radius }, rotationAngle: 0.0, sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE, arcSize: D2D1_ARC_SIZE_SMALL });
        };
        self.path((r.x + tl, r.y), D2D1_FIGURE_END_CLOSED, |s| {
            corner(s, tr, (x2 - tr, r.y), (x2, r.y + tr));
            corner(s, br, (x2, y2 - br), (x2 - br, y2));
            corner(s, bl, (r.x + bl, y2), (r.x, y2 - bl));
            corner(s, tl, (r.x, r.y + tl), (r.x + tl, r.y));
        })
    }

    /// Retângulo com um raio para cada canto: cima-esquerda, cima-direita, baixo-direita, baixo-esquerda.
    pub fn shape(&mut self, r: Rect, corners: [f32; 4], paint: impl Into<Paint>) -> Result<()> {
        let (g, ink) = (self.corners(r, corners)?, self.ink(paint.into(), r)?);
        unsafe { self.ctx.FillGeometry(&g, &ink, None) };
        Ok(())
    }

    pub fn shape_outline(&mut self, r: Rect, corners: [f32; 4], width: f32, paint: impl Into<Paint>) -> Result<()> {
        let (g, ink) = (self.corners(r, corners)?, self.ink(paint.into(), r)?);
        unsafe { self.ctx.DrawGeometry(&g, &ink, width, None) };
        Ok(())
    }

    fn path(&self, start: (f32, f32), end: D2D1_FIGURE_END, draw: impl FnOnce(&ID2D1GeometrySink)) -> Result<ID2D1PathGeometry> {
        unsafe {
            let g = self.factory.CreatePathGeometry()?;
            let sink = g.Open()?;
            sink.BeginFigure(v(start.0, start.1), D2D1_FIGURE_BEGIN_FILLED);
            draw(&sink);
            sink.EndFigure(end);
            sink.Close()?;
            Ok(g)
        }
    }

    /// Uma linha de texto centralizada na altura de r. O que não cabe termina em "…".
    pub fn text(&mut self, text: &str, r: Rect, font: Font, align: Align, c: Color) -> Result<()> {
        self.write(text, r, font, align, c).map(drop)
    }

    /// O mesmo que text, e devolve a largura que o texto ocupou.
    pub fn write(&mut self, text: &str, r: Rect, font: Font, align: Align, c: Color) -> Result<f32> {
        let layout = self.layout(text, r.w, font, align)?;
        unsafe {
            let mut m = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut m)?;
            let y = r.y + (r.h - m.height) / 2.0;
            // Com pouco fundo atrás, uma sombra segura a leitura em cima de qualquer coisa. Texto escuro já vem sobre branco.
            if self.glass < 0.6 && c.0.to_be_bytes().iter().any(|b| *b > 128) {
                let shadow = self.ink((0, 0.9 - self.glass).into(), r)?;
                self.ctx.DrawTextLayout(v(r.x + 1.0, y + 1.0), &layout, &shadow, D2D1_DRAW_TEXT_OPTIONS_NONE);
            }
            let ink = self.ink(c.into(), r)?; // só depois da sombra: o pincel é o mesmo
            self.ctx.DrawTextLayout(v(r.x, y), &layout, &ink, D2D1_DRAW_TEXT_OPTIONS_NONE);
            #[cfg(test)]
            {
                let (mut line, mut n) = ([DWRITE_LINE_METRICS::default()], 0);
                layout.GetLineMetrics(Some(&mut line), &mut n)?;
                if line[0].isTrimmed.as_bool() {
                    self.cut.push(text.into());
                }
            }
            Ok(m.width)
        }
    }

    fn layout(&mut self, text: &str, width: f32, font: Font, align: Align) -> Result<IDWriteTextLayout> {
        if self.lang != crate::lang::now() {
            // a língua decide qual letra do Windows completa a nossa em chinês, hindi, árabe e bengali
            self.lang = crate::lang::now();
            self.formats.clear();
            self.layouts.clear();
        }
        let key = (text.to_string(), font, align, width as u32);
        if let Some(l) = self.layouts.get(&key) {
            return Ok(l.clone());
        }
        let format = self.format(font, align)?;
        let chars: Vec<u16> = text.encode_utf16().collect();
        let layout = unsafe {
            let l = self.write.CreateTextLayout(&chars, &format, width, 100.0)?;
            // Frase em árabe corre da direita para a esquerda, mas continua encostada no lado que o desenho pediu.
            if text.chars().find(|c| c.is_alphabetic()).is_some_and(|c| ('\u{600}'..'\u{700}').contains(&c)) {
                l.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT)?;
                l.SetTextAlignment(match align { Align::Left => DWRITE_TEXT_ALIGNMENT_TRAILING, Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER, Align::Right => DWRITE_TEXT_ALIGNMENT_LEADING })?;
            }
            l.SetTypography(&self.digits, DWRITE_TEXT_RANGE { startPosition: 0, length: chars.len() as u32 })?;
            l
        };
        if self.layouts.len() > 600 {
            self.layouts.clear(); // os números mudam sem parar; sem isto a memória só cresceria
        }
        self.layouts.insert(key, layout.clone());
        Ok(layout)
    }

    fn format(&mut self, font: Font, align: Align) -> Result<IDWriteTextFormat3> {
        if let Some(f) = self.formats.get(&(font, align)) {
            return Ok(f.clone());
        }
        let axis = |tag, value| DWRITE_FONT_AXIS_VALUE { axisTag: tag, value };
        let axes = [axis(DWRITE_FONT_AXIS_TAG_WEIGHT, font.1 as f32), axis(DWRITE_FONT_AXIS_TAG_WIDTH, if font.0 >= 20 { 110.0 } else { 100.0 })];
        let f = unsafe {
            let f = self.write.CreateTextFormat(&HSTRING::from(FAMILY), &self.fonts, &axes, font.0 as f32, &HSTRING::from(crate::lang::t().locale))?;
            f.SetTextAlignment(match align { Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING, Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER, Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING })?;
            f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            f.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &self.write.CreateEllipsisTrimmingSign(&f)?)?;
            f
        };
        self.formats.insert((font, align), f.clone());
        Ok(f)
    }
}

const FAMILY: &str = "Archivo SemiBold"; // é assim que o arquivo se apresenta; o peso e a largura vêm dos eixos

/// A fonte vai dentro do .exe, compactada.
fn load_font(write: &IDWriteFactory6) -> Result<IDWriteFontCollection2> {
    static FONT: &[u8] = include_bytes!("../assets/archivo.woff2");
    unsafe {
        let stream = write.UnpackFontFile(DWRITE_CONTAINER_TYPE_WOFF2, FONT.as_ptr().cast(), FONT.len() as u32)?;
        let size = stream.GetFileSize()?;
        let (mut data, mut context) = (std::ptr::null_mut(), std::ptr::null_mut());
        stream.ReadFileFragment(&mut data, 0, size, &mut context)?;
        let loader = write.CreateInMemoryFontFileLoader()?;
        write.RegisterFontFileLoader(&loader)?;
        let file = loader.CreateInMemoryFontFileReference(write, data, size as u32, &stream)?;
        let set = write.CreateFontSetBuilder()?.cast::<IDWriteFontSetBuilder1>()?;
        set.AddFontFile(&file)?;
        write.CreateFontCollectionFromFontSet(&set.CreateFontSet()?, DWRITE_FONT_FAMILY_MODEL_TYPOGRAPHIC)
    }
}

#[cfg(test)]
#[test]
fn a_fonte_do_exe_abre_com_o_nome_esperado() {
    unsafe {
        let write: IDWriteFactory6 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_ISOLATED).unwrap();
        let (mut index, mut found) = (0, Default::default());
        load_font(&write).unwrap().FindFamilyName(&HSTRING::from(FAMILY), &mut index, &mut found).unwrap();
        assert!(found.as_bool(), "sem ela o texto sairia na letra padrão do Windows, sem erro nenhum");
    }
}
