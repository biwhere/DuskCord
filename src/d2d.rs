use crate::win32_util::{create_wic_factory, to_wide};
use windows::core::PCWSTR;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_OPEN,
    D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT, D2D_RECT_F, D2D_SIZE_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1RenderTarget,
    ID2D1SolidColorBrush, ID2D1StrokeStyle, D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE,
    D2D1_ARC_SIZE_SMALL, D2D1_CAP_STYLE_ROUND, D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_GAMMA_2_2, D2D1_HWND_RENDER_TARGET_PROPERTIES,
    D2D1_LINE_JOIN_ROUND, D2D1_PRESENT_OPTIONS_NONE, D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES,
    D2D1_SWEEP_DIRECTION_CLOCKWISE, D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_BOLD,
    DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TRIMMING,
    DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Imaging::IWICImagingFactory;
use windows_numerics::Vector2;

#[derive(Debug, Clone, Copy, Default)]
pub struct RectF {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl RectF {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn cx(&self) -> f32 {
        self.x + self.w * 0.5
    }
    pub fn cy(&self) -> f32 {
        self.y + self.h * 0.5
    }
    pub fn to_d2d(&self) -> D2D_RECT_F {
        D2D_RECT_F {
            left: self.x,
            top: self.y,
            right: self.x + self.w,
            bottom: self.y + self.h,
        }
    }
}

pub struct D2dResources {
    pub factory: ID2D1Factory,
    pub wic: Option<IWICImagingFactory>,
    pub stroke_round: ID2D1StrokeStyle,

    pub font_brand: IDWriteTextFormat,
    pub font_ui: IDWriteTextFormat,
    pub font_ui_med: IDWriteTextFormat,
    pub font_small: IDWriteTextFormat,
    pub font_badge: IDWriteTextFormat,
    pub font_mono: IDWriteTextFormat,
    pub font_title: IDWriteTextFormat,
}

impl D2dResources {
    pub fn new() -> windows::core::Result<Self> {
        let factory: ID2D1Factory =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
        let dwrite: IDWriteFactory =
            unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
        let wic = create_wic_factory();

        let stroke_props = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            dashCap: D2D1_CAP_STYLE_ROUND,
            lineJoin: D2D1_LINE_JOIN_ROUND,
            miterLimit: 4.0,
            ..Default::default()
        };
        let stroke_round = unsafe { factory.CreateStrokeStyle(&stroke_props, None)? };

        let make_fmt = |family: &str,
                        size: f32,
                        weight: windows::Win32::Graphics::DirectWrite::DWRITE_FONT_WEIGHT|
         -> windows::core::Result<IDWriteTextFormat> {
            let fam = to_wide(family);
            let loc = to_wide("en-US");
            unsafe {
                let fmt = dwrite.CreateTextFormat(
                    PCWSTR(fam.as_ptr()),
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    PCWSTR(loc.as_ptr()),
                )?;
                let _ = fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                let _ = fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                let trim = DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    delimiter: 0,
                    delimiterCount: 0,
                };
                if let Ok(ellipsis) = dwrite.CreateEllipsisTrimmingSign(&fmt) {
                    let _ = fmt.SetTrimming(&trim, &ellipsis);
                }
                Ok(fmt)
            }
        };

        let font_brand = make_fmt("Segoe UI", 12.5, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
        let font_ui = make_fmt("Segoe UI", 12.5, DWRITE_FONT_WEIGHT_NORMAL)?;
        let font_ui_med = make_fmt("Segoe UI", 12.5, DWRITE_FONT_WEIGHT_MEDIUM)?;
        let font_small = make_fmt("Segoe UI", 11.2, DWRITE_FONT_WEIGHT_MEDIUM)?;
        let font_badge = {
            let fmt = make_fmt("Segoe UI", 9.5, DWRITE_FONT_WEIGHT_BOLD)?;
            unsafe {
                let _ = fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
            }
            fmt
        };
        let font_mono = make_fmt("Consolas", 10.8, DWRITE_FONT_WEIGHT_MEDIUM)?;
        let font_title = make_fmt("Segoe UI", 16.0, DWRITE_FONT_WEIGHT_BOLD)?;

        Ok(Self {
            factory,
            wic,
            stroke_round,
            font_brand,
            font_ui,
            font_ui_med,
            font_small,
            font_badge,
            font_mono,
            font_title,
        })
    }

    pub fn create_hwnd_target(
        &self,
        hwnd: HWND,
        width_px: u32,
        height_px: u32,
        dpi_scale: f32,
    ) -> windows::core::Result<ID2D1HwndRenderTarget> {
        let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0 * dpi_scale,
            dpiY: 96.0 * dpi_scale,
            ..Default::default()
        };
        let hwnd_props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
            hwnd,
            pixelSize: D2D_SIZE_U {
                width: width_px.max(1),
                height: height_px.max(1),
            },
            presentOptions: D2D1_PRESENT_OPTIONS_NONE,
        };
        unsafe {
            let rt = self.factory.CreateHwndRenderTarget(&rt_props, &hwnd_props)?;
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE);
            Ok(rt)
        }
    }

    pub fn brush(&self, rt: &ID2D1RenderTarget, color: D2D1_COLOR_F) -> Option<ID2D1SolidColorBrush> {
        unsafe { rt.CreateSolidColorBrush(&color, None).ok() }
    }

    pub fn fill_radial_glow(
        &self,
        rt: &ID2D1RenderTarget,
        rc: RectF,
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        color: D2D1_COLOR_F,
    ) {
        let stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color,
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: D2D1_COLOR_F { a: 0.0, ..color },
            },
        ];
        unsafe {
            let Ok(coll) =
                rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
            else {
                return;
            };
            let props = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                center: Vector2 { X: cx, Y: cy },
                gradientOriginOffset: Vector2 { X: 0.0, Y: 0.0 },
                radiusX: rx.max(1.0),
                radiusY: ry.max(1.0),
            };
            let Ok(brush) = rt.CreateRadialGradientBrush(&props, None, &coll) else {
                return;
            };
            rt.FillRectangle(&rc.to_d2d(), &brush);
        }
    }

    pub fn fill_rect(&self, rt: &ID2D1RenderTarget, r: RectF, color: D2D1_COLOR_F) {
        if let Some(b) = self.brush(rt, color) {
            unsafe { rt.FillRectangle(&r.to_d2d(), &b) };
        }
    }

    pub fn fill_round_rect(&self, rt: &ID2D1RenderTarget, r: RectF, rad: f32, color: D2D1_COLOR_F) {
        if let Some(b) = self.brush(rt, color) {
            let rr = D2D1_ROUNDED_RECT {
                rect: r.to_d2d(),
                radiusX: rad,
                radiusY: rad,
            };
            unsafe { rt.FillRoundedRectangle(&rr, &b) };
        }
    }

    pub fn stroke_round_rect(
        &self,
        rt: &ID2D1RenderTarget,
        r: RectF,
        rad: f32,
        stroke_w: f32,
        color: D2D1_COLOR_F,
    ) {
        if let Some(b) = self.brush(rt, color) {
            let rr = D2D1_ROUNDED_RECT {
                rect: r.to_d2d(),
                radiusX: rad,
                radiusY: rad,
            };
            unsafe { rt.DrawRoundedRectangle(&rr, &b, stroke_w, None) };
        }
    }

    pub fn fill_circle(&self, rt: &ID2D1RenderTarget, cx: f32, cy: f32, r: f32, color: D2D1_COLOR_F) {
        if let Some(b) = self.brush(rt, color) {
            let e = D2D1_ELLIPSE {
                point: Vector2 { X: cx, Y: cy },
                radiusX: r,
                radiusY: r,
            };
            unsafe { rt.FillEllipse(&e, &b) };
        }
    }

    pub fn draw_line(
        &self,
        rt: &ID2D1RenderTarget,
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        w: f32,
        color: D2D1_COLOR_F,
    ) {
        if let Some(b) = self.brush(rt, color) {
            unsafe {
                rt.DrawLine(
                    Vector2 { X: x1, Y: y1 },
                    Vector2 { X: x2, Y: y2 },
                    &b,
                    w,
                    Some(&self.stroke_round),
                );
            }
        }
    }

    pub fn draw_text(
        &self,
        rt: &ID2D1RenderTarget,
        text: &str,
        r: RectF,
        fmt: &IDWriteTextFormat,
        color: D2D1_COLOR_F,
        align: TextAlign,
    ) {
        let Some(b) = self.brush(rt, color) else {
            return;
        };
        let wide = to_wide(text);
        let len = wide.len().saturating_sub(1);
        unsafe {
            let ta = match align {
                TextAlign::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                TextAlign::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                TextAlign::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            };
            let _ = fmt.SetTextAlignment(ta);
            rt.DrawText(
                &wide[..len],
                fmt,
                &r.to_d2d(),
                &b,
                Default::default(),
                Default::default(),
            );
        }
    }

    pub fn draw_arc_spinner(
        &self,
        rt: &ID2D1RenderTarget,
        cx: f32,
        cy: f32,
        radius: f32,
        start_rad: f32,
        sweep_rad: f32,
        stroke_w: f32,
        color: D2D1_COLOR_F,
    ) {
        let Some(b) = self.brush(rt, color) else {
            return;
        };
        let end_rad = start_rad + sweep_rad;
        let p0 = Vector2 {
            X: cx + radius * start_rad.cos(),
            Y: cy + radius * start_rad.sin(),
        };
        let p1 = Vector2 {
            X: cx + radius * end_rad.cos(),
            Y: cy + radius * end_rad.sin(),
        };
        unsafe {
            let Ok(geo) = self.factory.CreatePathGeometry() else {
                return;
            };
            let Ok(sink) = geo.Open() else {
                return;
            };
            sink.BeginFigure(p0, D2D1_FIGURE_BEGIN_HOLLOW);
            let arc = D2D1_ARC_SEGMENT {
                point: p1,
                size: D2D_SIZE_F {
                    width: radius,
                    height: radius,
                },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: if sweep_rad > std::f32::consts::PI {
                    D2D1_ARC_SIZE_LARGE
                } else {
                    D2D1_ARC_SIZE_SMALL
                },
            };
            sink.AddArc(&arc);
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            let _ = sink.Close();
            rt.DrawGeometry(&geo, &b, stroke_w, Some(&self.stroke_round));
        }
    }

    pub fn draw_icon(
        &self,
        rt: &ID2D1RenderTarget,
        icon: Icon,
        cx: f32,
        cy: f32,
        size: f32,
        color: D2D1_COLOR_F,
    ) {
        let s = size / 16.0;
        let w = (1.3 * s).max(1.05);
        match icon {
            Icon::Minimize => {
                self.draw_line(rt, cx - 5.0 * s, cy, cx + 5.0 * s, cy, w, color);
            }
            Icon::Maximize => {
                let r = RectF::new(cx - 4.4 * s, cy - 4.4 * s, 8.8 * s, 8.8 * s);
                self.stroke_round_rect(rt, r, 1.2 * s, w, color);
            }
            Icon::Restore => {
                let r1 = RectF::new(cx - 2.6 * s, cy - 4.8 * s, 7.2 * s, 7.2 * s);
                self.stroke_round_rect(rt, r1, 1.0 * s, w, color);
                let r2 = RectF::new(cx - 4.8 * s, cy - 2.4 * s, 7.2 * s, 7.2 * s);
                self.stroke_round_rect(rt, r2, 1.0 * s, w, color);
            }
            Icon::Close => {
                self.draw_line(rt, cx - 4.4 * s, cy - 4.4 * s, cx + 4.4 * s, cy + 4.4 * s, w, color);
                self.draw_line(rt, cx + 4.4 * s, cy - 4.4 * s, cx - 4.4 * s, cy + 4.4 * s, w, color);
            }
            Icon::Reload => {
                self.draw_arc_spinner(rt, cx, cy, 4.9 * s, -0.5, 4.9, w, color);
                let ax = cx + 4.9 * s * (-0.5f32).cos();
                let ay = cy + 4.9 * s * (-0.5f32).sin();
                self.draw_line(rt, ax, ay, ax - 3.0 * s, ay - 0.6 * s, w, color);
                self.draw_line(rt, ax, ay, ax - 0.4 * s, ay - 3.0 * s, w, color);
            }
            Icon::Home => {
                self.draw_line(rt, cx - 5.2 * s, cy - 0.5 * s, cx, cy - 5.0 * s, w, color);
                self.draw_line(rt, cx, cy - 5.0 * s, cx + 5.2 * s, cy - 0.5 * s, w, color);
                let r = RectF::new(cx - 3.6 * s, cy - 1.0 * s, 7.2 * s, 6.2 * s);
                self.stroke_round_rect(rt, r, 1.0 * s, w, color);
            }
            Icon::Pin => {
                self.draw_line(rt, cx, cy + 1.5 * s, cx, cy + 5.5 * s, w, color);
                let r = RectF::new(cx - 3.2 * s, cy - 4.8 * s, 6.4 * s, 6.0 * s);
                self.stroke_round_rect(rt, r, 1.5 * s, w, color);
                self.draw_line(rt, cx - 4.5 * s, cy + 1.2 * s, cx + 4.5 * s, cy + 1.2 * s, w, color);
            }
            Icon::Settings => {
                self.draw_arc_spinner(rt, cx, cy, 2.3 * s, 0.0, 6.2, w, color);
                for i in 0..6 {
                    let a = (i as f32) * std::f32::consts::PI / 3.0;
                    let x1 = cx + 4.0 * s * a.cos();
                    let y1 = cy + 4.0 * s * a.sin();
                    let x2 = cx + 5.6 * s * a.cos();
                    let y2 = cy + 5.6 * s * a.sin();
                    self.draw_line(rt, x1, y1, x2, y2, w * 1.15, color);
                }
            }
            Icon::Spark => {
                self.draw_line(rt, cx, cy - 5.2 * s, cx, cy + 5.2 * s, w, color);
                self.draw_line(rt, cx - 5.2 * s, cy, cx + 5.2 * s, cy, w, color);
                self.draw_line(rt, cx - 2.6 * s, cy - 2.6 * s, cx + 2.6 * s, cy + 2.6 * s, w * 0.85, color);
                self.draw_line(rt, cx + 2.6 * s, cy - 2.6 * s, cx - 2.6 * s, cy + 2.6 * s, w * 0.85, color);
            }
            Icon::Cpu => {
                let r = RectF::new(cx - 3.6 * s, cy - 3.6 * s, 7.2 * s, 7.2 * s);
                self.stroke_round_rect(rt, r, 1.0 * s, w, color);
                for off in [-1.8f32, 1.8] {
                    self.draw_line(rt, cx + off * s, cy - 5.6 * s, cx + off * s, cy - 3.6 * s, w, color);
                    self.draw_line(rt, cx + off * s, cy + 3.6 * s, cx + off * s, cy + 5.6 * s, w, color);
                    self.draw_line(rt, cx - 5.6 * s, cy + off * s, cx - 3.6 * s, cy + off * s, w, color);
                    self.draw_line(rt, cx + 3.6 * s, cy + off * s, cx + 5.6 * s, cy + off * s, w, color);
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Minimize,
    Maximize,
    Restore,
    Close,
    Reload,
    Home,
    Pin,
    Settings,
    Spark,
    Cpu,
}
