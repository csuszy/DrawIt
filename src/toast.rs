use std::sync::Mutex;
use std::ptr;
use windows::core::{w, PCWSTR, Result};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory, ID2D1RenderTarget,
    ID2D1SolidColorBrush, ID2D1StrokeStyle,
    D2D1_CAP_STYLE_ROUND, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_LINE_JOIN_ROUND,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_DEFAULT,
    D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_BOLD,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject,
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    BLENDFUNCTION, DIB_RGB_COLORS, HGDIOBJ,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetCursorPos, KillTimer, PostMessageW,
    RegisterClassExW, SetTimer, SetWindowPos, ShowWindow, UpdateLayeredWindow, HWND_TOPMOST,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE,
    ULW_ALPHA, WM_DESTROY, WM_TIMER, WM_USER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

const WM_SHOW_TOAST: u32 = WM_USER + 101;
const TIMER_TOAST_HIDE: usize = 1;
const TOAST_DURATION_MS: u32 = 2200;

static GLOBAL_TOAST_HWND: Mutex<Option<isize>> = Mutex::new(None);
static PENDING_TOAST_MSG: Mutex<Option<String>> = Mutex::new(None);

pub struct ToastRenderer {
    #[allow(dead_code)]
    factory: ID2D1Factory,
    #[allow(dead_code)]
    dwrite_factory: IDWriteFactory,
    dc_target: ID2D1DCRenderTarget,
    brush: ID2D1SolidColorBrush,
    #[allow(dead_code)]
    stroke: ID2D1StrokeStyle,
    text_format: IDWriteTextFormat,
}

impl ToastRenderer {
    pub fn new() -> Result<Self> {
        unsafe {
            let factory: ID2D1Factory =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dwrite_factory: IDWriteFactory =
                DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;

            let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 0.0,
                dpiY: 0.0,
                usage: D2D1_RENDER_TARGET_USAGE_NONE,
                minLevel: windows::Win32::Graphics::Direct2D::D2D1_FEATURE_LEVEL_DEFAULT,
            };

            let dc_target = factory.CreateDCRenderTarget(&rt_props)?;

            let initial_color = D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
            let render_target: &ID2D1RenderTarget = &dc_target;
            let brush = render_target.CreateSolidColorBrush(&initial_color, None)?;

            let stroke_props = D2D1_STROKE_STYLE_PROPERTIES {
                startCap: D2D1_CAP_STYLE_ROUND,
                endCap: D2D1_CAP_STYLE_ROUND,
                dashCap: D2D1_CAP_STYLE_ROUND,
                lineJoin: D2D1_LINE_JOIN_ROUND,
                ..Default::default()
            };
            let stroke = factory.CreateStrokeStyle(&stroke_props, None)?;

            let text_format = dwrite_factory.CreateTextFormat(
                w!("Segoe UI"),
                None,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                13.0,
                w!("hu-HU"),
            )?;
            let _ = text_format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
            let _ = text_format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);

            Ok(Self {
                factory,
                dwrite_factory,
                dc_target,
                brush,
                stroke,
                text_format,
            })
        }
    }

    pub fn render_and_update(&self, hwnd: HWND, msg: &str) {
        unsafe {
            let text_len = msg.chars().count() as f32;
            let pill_w = (text_len * 9.5 + 56.0).clamp(190.0, 580.0);
            let pill_h = 40.0;
            let shadow_pad = 12.0;

            let total_w = (pill_w + shadow_pad * 2.0).ceil() as i32;
            let total_h = (pill_h + shadow_pad * 2.0).ceil() as i32;

            // Get focused monitor dimensions for placement
            let mut cursor_pt = windows::Win32::Foundation::POINT { x: 0, y: 0 };
            let _ = GetCursorPos(&mut cursor_pt);

            let monitors = crate::screen::get_all_monitors();
            let mon = monitors
                .iter()
                .find(|m| {
                    cursor_pt.x >= m.x
                        && cursor_pt.x < m.x + m.width as i32
                        && cursor_pt.y >= m.y
                        && cursor_pt.y < m.y + m.height as i32
                })
                .or_else(|| monitors.first())
                .cloned();

            let (dst_x, dst_y) = if let Some(m) = mon {
                (
                    m.x + ((m.width as i32 - total_w) / 2),
                    m.y + m.height as i32 - 100 - total_h / 2,
                )
            } else {
                (200, 400)
            };

            // Create memory DC and 32-bit ARGB DIB
            let mem_dc = CreateCompatibleDC(None);
            if mem_dc.0.is_null() {
                return;
            }

            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: total_w,
                    biHeight: -total_h, // Top-down DIB
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    biSizeImage: (total_w * total_h * 4) as u32,
                    biXPelsPerMeter: 0,
                    biYPelsPerMeter: 0,
                    biClrUsed: 0,
                    biClrImportant: 0,
                },
                bmiColors: [windows::Win32::Graphics::Gdi::RGBQUAD::default()],
            };

            let mut bits_ptr: *mut std::ffi::c_void = ptr::null_mut();
            let hbitmap = match CreateDIBSection(
                mem_dc,
                &bmi,
                DIB_RGB_COLORS,
                &mut bits_ptr,
                None,
                0,
            ) {
                Ok(h) if !bits_ptr.is_null() => h,
                _ => {
                    let _ = DeleteDC(mem_dc);
                    return;
                }
            };

            let old_bmp = SelectObject(mem_dc, HGDIOBJ(hbitmap.0));

            let rc = RECT {
                left: 0,
                top: 0,
                right: total_w,
                bottom: total_h,
            };

            if self.dc_target.BindDC(mem_dc, &rc).is_ok() {
                let rt: &ID2D1RenderTarget = &self.dc_target;
                rt.BeginDraw();

                // Clear transparent
                rt.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));

                let pill_l = shadow_pad;
                let pill_t = shadow_pad;
                let pill_r = pill_l + pill_w;
                let pill_b = pill_t + pill_h;
                let radius = pill_h / 2.0;

                // 1. Soft Drop shadow (premultiplied)
                self.brush.SetColor(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.40 });
                let shadow_rect = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: pill_l - 2.0,
                        top: pill_t + 2.0,
                        right: pill_r + 2.0,
                        bottom: pill_b + 4.0,
                    },
                    radiusX: radius,
                    radiusY: radius,
                };
                rt.FillRoundedRectangle(&shadow_rect, &self.brush);

                // 2. Translucent dark frosted background (premultiplied alpha)
                let a = 0.94;
                self.brush.SetColor(&D2D1_COLOR_F {
                    r: 0.07 * a,
                    g: 0.09 * a,
                    b: 0.14 * a,
                    a,
                });
                let bg_rect = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: pill_l,
                        top: pill_t,
                        right: pill_r,
                        bottom: pill_b,
                    },
                    radiusX: radius,
                    radiusY: radius,
                };
                rt.FillRoundedRectangle(&bg_rect, &self.brush);

                // 3. Border highlight: amber for warnings/errors, cyan-blue for success
                let is_err = msg.contains("Sikertelen")
                    || msg.contains("Nem található")
                    || msg.contains("Túl kicsi")
                    || msg.contains("failed")
                    || msg.contains("No text")
                    || msg.contains("too small");

                let border_col = if is_err {
                    let ba = 0.85;
                    D2D1_COLOR_F { r: 1.0 * ba, g: 0.45 * ba, b: 0.15 * ba, a: ba }
                } else {
                    let ba = 0.50;
                    D2D1_COLOR_F { r: 0.22 * ba, g: 0.74 * ba, b: 0.97 * ba, a: ba }
                };
                self.brush.SetColor(&border_col);
                rt.DrawRoundedRectangle(&bg_rect, &self.brush, 1.2, None);

                // 4. Icon indicator
                let icon_cx = pill_l + 20.0;
                let icon_cy = pill_t + pill_h / 2.0;

                if is_err {
                    // Warning / Error dot
                    self.brush.SetColor(&D2D1_COLOR_F { r: 1.0, g: 0.45, b: 0.15, a: 1.0 });
                    rt.FillEllipse(
                        &windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                            point: D2D_POINT_2F { x: icon_cx, y: icon_cy },
                            radiusX: 4.5,
                            radiusY: 4.5,
                        },
                        &self.brush,
                    );
                } else {
                    // Green-cyan checkmark dot
                    self.brush.SetColor(&D2D1_COLOR_F { r: 0.20, g: 0.85, b: 0.45, a: 1.0 });
                    rt.FillEllipse(
                        &windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE {
                            point: D2D_POINT_2F { x: icon_cx, y: icon_cy },
                            radiusX: 4.5,
                            radiusY: 4.5,
                        },
                        &self.brush,
                    );
                }

                // 5. Text
                self.brush.SetColor(&D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 });
                let text_w: Vec<u16> = msg.encode_utf16().collect();
                let text_rect = D2D_RECT_F {
                    left: icon_cx + 10.0,
                    top: pill_t,
                    right: pill_r - 12.0,
                    bottom: pill_b,
                };
                rt.DrawText(
                    &text_w,
                    &self.text_format,
                    &text_rect,
                    &self.brush,
                    windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS_NONE,
                    windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
                );

                let _ = rt.EndDraw(None, None);
            }

            // Update Layered Window
            let pt_dst = POINT { x: dst_x, y: dst_y };
            let size_dst = SIZE { cx: total_w, cy: total_h };
            let pt_src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };

            let _ = UpdateLayeredWindow(
                hwnd,
                None,
                Some(&pt_dst),
                Some(&size_dst),
                mem_dc,
                Some(&pt_src),
                windows::Win32::Foundation::COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );

            let _ = SelectObject(mem_dc, old_bmp);
            let _ = DeleteObject(HGDIOBJ(hbitmap.0));
            let _ = DeleteDC(mem_dc);
        }
    }
}

static RENDERER: Mutex<Option<ToastRenderer>> = Mutex::new(None);

unsafe extern "system" fn toast_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_SHOW_TOAST => {
            if let Ok(mut lock) = RENDERER.lock() {
                if lock.is_none() {
                    if let Ok(r) = ToastRenderer::new() {
                        *lock = Some(r);
                    }
                }
                let text_opt = PENDING_TOAST_MSG.lock().ok().and_then(|mut g| g.take());
                if let (Some(renderer), Some(text)) = (lock.as_ref(), text_opt) {
                    renderer.render_and_update(hwnd, &text);
                    let _ = SetWindowPos(
                        hwnd,
                        HWND_TOPMOST,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                    let _ = KillTimer(hwnd, TIMER_TOAST_HIDE);
                    let _ = SetTimer(hwnd, TIMER_TOAST_HIDE, TOAST_DURATION_MS, None);
                }
            }
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == TIMER_TOAST_HIDE {
                let _ = KillTimer(hwnd, TIMER_TOAST_HIDE);
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            if let Ok(mut lock) = RENDERER.lock() {
                *lock = None;
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub fn init_toast_window() -> Option<HWND> {
    unsafe {
        let h_instance = GetModuleHandleW(None).ok()?;
        let class_name = w!("DrawItToastWindow");

        let wnd_class = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: windows::Win32::UI::WindowsAndMessaging::WNDCLASS_STYLES(0),
            lpfnWndProc: Some(toast_wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: h_instance.into(),
            hIcon: windows::Win32::UI::WindowsAndMessaging::HICON(ptr::null_mut()),
            hCursor: windows::Win32::UI::WindowsAndMessaging::HCURSOR(ptr::null_mut()),
            hbrBackground: windows::Win32::Graphics::Gdi::HBRUSH(ptr::null_mut()),
            lpszMenuName: PCWSTR::null(),
            lpszClassName: class_name,
            hIconSm: windows::Win32::UI::WindowsAndMessaging::HICON(ptr::null_mut()),
        };

        let _ = RegisterClassExW(&wnd_class);

        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE,
            class_name,
            w!("DrawItToast"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            h_instance,
            None,
        ).ok()?;

        if let Ok(mut lock) = GLOBAL_TOAST_HWND.lock() {
            *lock = Some(hwnd.0 as isize);
        }

        Some(hwnd)
    }
}

pub fn show_toast(msg: &str) {
    if let Ok(mut lock) = PENDING_TOAST_MSG.lock() {
        *lock = Some(msg.to_string());
    }
    if let Ok(lock) = GLOBAL_TOAST_HWND.lock() {
        if let Some(raw) = *lock {
            unsafe {
                let hwnd = HWND(raw as *mut _);
                let _ = PostMessageW(hwnd, WM_SHOW_TOAST, WPARAM(0), LPARAM(0));
            }
        }
    }
}
