//! Desenho direto na placa de vídeo: Direct2D numa superfície transparente que o próprio Windows compõe por cima do jogo.
use std::collections::HashMap;
use windows::{
    Win32::{
        Foundation::{HMODULE, HWND},
        Graphics::{
            Direct2D::{Common::*, *},
            Direct3D::D3D_DRIVER_TYPE_HARDWARE,
            Direct3D11::*,
            DirectComposition::*,
            DirectWrite::*,
            Dxgi::{Common::*, *},
        },
    },
    core::{HSTRING, Interface, Result, w},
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

fn color((rgb, a): Color) -> D2D1_COLOR_F {
    let c = |shift: u32| (rgb >> shift & 255) as f32 / 255.0;
    D2D1_COLOR_F { r: c(16), g: c(8), b: c(0), a }
}
fn v(x: f32, y: f32) -> Vector2 {
    Vector2 { x, y }
}

pub struct Gpu {
    ctx: ID2D1DeviceContext,
    factory: ID2D1Factory,
    swap: IDXGISwapChain1,
    _composition: (IDCompositionDevice, IDCompositionTarget, IDCompositionVisual),
    brush: ID2D1SolidColorBrush,
    dash: ID2D1StrokeStyle,
    write: IDWriteFactory6,
    fonts: IDWriteFontCollection2,
    digits: IDWriteTypography,
    formats: HashMap<(Font, Align), IDWriteTextFormat3>,
    layouts: HashMap<(String, Font, Align, u32), IDWriteTextLayout>,
}

impl Gpu {
    pub fn new(hwnd: HWND, width: u32, height: u32) -> Result<Self> {
        unsafe {
            let mut d3d = None;
            D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut d3d), None, None)?;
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
            let factory = ctx.GetFactory()?;
            let dash = factory.CreateStrokeStyle(&D2D1_STROKE_STYLE_PROPERTIES { dashStyle: D2D1_DASH_STYLE_DASH, ..Default::default() }, None)?;
            let write: IDWriteFactory6 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_ISOLATED)?;
            let digits = write.CreateTypography()?;
            digits.AddFontFeature(DWRITE_FONT_FEATURE { nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, parameter: 1 })?;
            Ok(Self {
                brush: ctx.CreateSolidColorBrush(&color((0, 1.0)), None)?,
                fonts: load_font(&write)?,
                _composition: (composition, target, visual),
                ctx, factory, swap, dash, write, digits,
                formats: HashMap::new(),
                layouts: HashMap::new(),
            })
        }
    }

    /// Um quadro inteiro. sync espera a tela, para quando nada mais marca o ritmo.
    pub fn frame(&mut self, sync: bool, draw: impl FnOnce(&mut Self)) -> Result<()> {
        unsafe {
            let surface: IDXGISurface = self.swap.GetBuffer(0)?;
            let target = self.ctx.CreateBitmapFromDxgiSurface(&surface, Some(&D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                ..Default::default()
            }))?;
            self.ctx.SetTarget(&target);
            self.ctx.BeginDraw();
            self.ctx.Clear(Some(&D2D1_COLOR_F::default()));
            draw(self);
            let drawn = self.ctx.EndDraw(None, None);
            self.ctx.SetTarget(None);
            drawn?;
            self.swap.Present(sync as u32, DXGI_PRESENT(0)).ok()
        }
    }

    /// Daqui em diante, desenha a partir de (x, y) com este tamanho.
    pub fn origin(&self, x: f32, y: f32, scale: f32) {
        unsafe { self.ctx.SetTransform(&Matrix3x2 { m11: scale, m12: 0.0, m21: 0.0, m22: scale, m31: x, m32: y }) }
    }

    fn ink(&self, c: Color) -> &ID2D1SolidColorBrush {
        unsafe { self.brush.SetColor(&color(c)) };
        &self.brush
    }

    pub fn fill(&self, r: Rect, radius: f32, c: Color) {
        let r = D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: radius, radiusY: radius };
        unsafe { self.ctx.FillRoundedRectangle(&r, self.ink(c)) }
    }

    pub fn outline(&self, r: Rect, radius: f32, width: f32, dashed: bool, c: Color) {
        let r = D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: radius, radiusY: radius };
        unsafe { self.ctx.DrawRoundedRectangle(&r, self.ink(c), width, dashed.then_some(&self.dash)) }
    }

    pub fn dot(&self, x: f32, y: f32, radius: f32, c: Color) {
        unsafe { self.ctx.FillEllipse(&D2D1_ELLIPSE { point: v(x, y), radiusX: radius, radiusY: radius }, self.ink(c)) }
    }

    /// Mancha que some para fora, a partir do centro; só a parte dentro de r aparece.
    pub fn glow(&self, r: Rect, (x, y): (f32, f32), radius: f32, c: Color) -> Result<()> {
        unsafe {
            let stop = |position, a| D2D1_GRADIENT_STOP { position, color: color((c.0, c.1 * a)) };
            let stops = self.ctx.cast::<ID2D1RenderTarget>()?.CreateGradientStopCollection(&[stop(0.0, 1.0), stop(0.35, 0.8), stop(1.0, 0.0)], D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
            let shape = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center: v(x, y), gradientOriginOffset: v(0.0, 0.0), radiusX: radius, radiusY: radius };
            self.ctx.FillRectangle(&r.d2d(), &self.ctx.CreateRadialGradientBrush(&shape, None, &stops)?);
            Ok(())
        }
    }

    pub fn polyline(&self, points: &[(f32, f32)], width: f32, c: Color) -> Result<()> {
        let [first, rest @ ..] = points else { return Ok(()) };
        if rest.is_empty() {
            return Ok(()); // o Direct2D quebra com uma lista vazia
        }
        let rest: Vec<Vector2> = rest.iter().map(|p| v(p.0, p.1)).collect();
        self.path(*first, D2D1_FIGURE_END_OPEN, |s| unsafe { s.AddLines(&rest) }).map(|g| unsafe { self.ctx.DrawGeometry(&g, self.ink(c), width, None) })
    }

    /// Anel que enche no sentido horário a partir de baixo.
    pub fn ring(&self, (x, y): (f32, f32), radius: f32, part: f32, width: f32, c: Color) -> Result<()> {
        let part = part.clamp(0.0, 0.9999); // a volta completa teria começo e fim no mesmo ponto, e não desenha nada
        let (sin, cos) = (part * std::f32::consts::TAU).sin_cos();
        let arc = D2D1_ARC_SEGMENT {
            point: v(x - radius * sin, y + radius * cos),
            size: D2D_SIZE_F { width: radius, height: radius },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
            arcSize: if part > 0.5 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
        };
        self.path((x, y + radius), D2D1_FIGURE_END_OPEN, |s| unsafe { s.AddArc(&arc) }).map(|g| unsafe { self.ctx.DrawGeometry(&g, self.ink(c), width, None) })
    }

    /// Retângulo com um raio para cada canto: cima-esquerda, cima-direita, baixo-direita, baixo-esquerda.
    pub fn shape(&self, r: Rect, [tl, tr, br, bl]: [f32; 4], c: Color) -> Result<()> {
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
        .map(|g| unsafe { self.ctx.FillGeometry(&g, self.ink(c), None) })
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
        let layout = self.layout(text, r.w, font, align)?;
        unsafe {
            let mut m = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut m)?;
            self.ctx.DrawTextLayout(v(r.x, r.y + (r.h - m.height) / 2.0), &layout, self.ink(c), D2D1_DRAW_TEXT_OPTIONS_NONE);
        }
        Ok(())
    }

    fn layout(&mut self, text: &str, width: f32, font: Font, align: Align) -> Result<IDWriteTextLayout> {
        let key = (text.to_string(), font, align, width as u32);
        if let Some(l) = self.layouts.get(&key) {
            return Ok(l.clone());
        }
        let format = self.format(font, align)?;
        let chars: Vec<u16> = text.encode_utf16().collect();
        let layout = unsafe {
            let l = self.write.CreateTextLayout(&chars, &format, width, 100.0)?;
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
        let axes = [axis(DWRITE_FONT_AXIS_TAG_WEIGHT, font.1 as f32), axis(DWRITE_FONT_AXIS_TAG_WIDTH, 112.0)];
        let f = unsafe {
            let f = self.write.CreateTextFormat(&HSTRING::from(FAMILY), &self.fonts, &axes, font.0 as f32, w!("pt-BR"))?;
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
