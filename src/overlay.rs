use std::cell::RefCell;
use std::collections::HashMap;
use std::mem;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    ReleaseDC, SelectObject, UpdateWindow, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT,
    DIB_RGB_COLORS, SRCCOPY,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, ReleaseCapture, SetActiveWindow, SetCapture, SetFocus,
    VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F1, VK_HOME, VK_LEFT, VK_MENU,
    VK_RETURN, VK_RIGHT, VK_RMENU, VK_SHIFT, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetCursorPos, GetSystemMetrics, KillTimer, LoadCursorW,
    LoadImageW, PostQuitMessage, RegisterClassExW, SendMessageW, SetCursor, SetForegroundWindow,
    SetTimer, SetWindowLongPtrW, GetWindowLongPtrW, SetWindowPos, ShowWindow, CS_HREDRAW,
    CS_VREDRAW, GWLP_USERDATA, HCURSOR, HICON, HWND_TOPMOST, IDC_ARROW, IDC_CROSS, IDC_HAND,
    IDC_IBEAM, IDC_SIZEALL, IDC_SIZEWE, IMAGE_ICON, LR_DEFAULTCOLOR, LR_SHARED, SM_CXICON,
    SM_CXSMICON, SM_CYICON, SM_CYSMICON, SW_HIDE, SW_SHOW, WM_ACTIVATE, WM_CHAR, WM_DESTROY,
    WM_ERASEBKGND, WM_KEYDOWN, WM_KEYUP, WM_KILLFOCUS, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_RBUTTONDOWN, WM_SETCURSOR, WM_SETICON, WM_SYSKEYDOWN,
    WM_TIMER, WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::d2d::D2DContext;
use crate::models::{ActiveModal, CanvasMode, DrawAction, DrawingHistory, ToolMode};
use crate::screen::{bgra_to_rgba, capture_screen, crop_bgra, ScreenCapture};
use crate::toolbar::{HitTestResult, OpenPopup, PopupAction, Toolbar, ToolbarItem};
use crate::utils::{
    copy_bgra_to_clipboard, copy_text_to_clipboard, create_anchor_for_monitor_by_cursor,
    read_text_from_clipboard, save_pdf_dialog, save_png_dialog,
};

const TIMER_TEXT_CARET: usize = 9997;
const TIMER_DBLCLICK_TEXT: usize = 9996;
const TIMER_HEX_COPIED: usize = 9995;

#[inline]
unsafe fn is_phys_down(vk: i32) -> bool {
    (GetAsyncKeyState(vk) as u16 & 0x8000) != 0
}

pub static IS_OVERLAY_OPEN: AtomicBool = AtomicBool::new(false);

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum SnipAction {
    Copy,
    CopyText,
    SavePng,
    SavePdf,
    Cancel,
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub enum CurvePhase {
    Idle,
    Bending { start: (f32, f32), end: (f32, f32) },
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ModalButton {
    Close,
    Action,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TextDragMode {
    None,
    MovingBox,
    ResizingLeft,
    ResizingRight,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TextHoverZone {
    MoveGrip,
    ResizeLeft,
    ResizeRight,
    ShadowBtn,
    BgBtn,
    DoneBtn,
    InsideText,
}

#[derive(Clone, Debug)]
pub struct TextEditorState {
    pub pos: (f32, f32),
    pub width: f32,
    pub text: String,
    pub cursor_idx: usize,
    pub select_all: bool,
    pub color: (u8, u8, u8),
    pub font_size: f32,
    pub has_shadow: bool,
    pub has_background: bool,
    pub insert_index: Option<usize>,
    pub restore_tool: Option<ToolMode>,
    pub restore_base_tool: Option<ToolMode>,
}

#[derive(Clone, Debug)]
pub struct PendingDoubleClick {
    pub down_time: std::time::Instant,
    pub pos: (f32, f32),
    pub text_idx: usize,
    pub pre_click_action_len: usize,
    pub pre_click_next_number: usize,
    pub created_bend_phase: bool,
    pub deferred_new_text: bool,
}

pub struct TextEditorLayout {
    pub box_rect: (f32, f32, f32, f32),
    pub bar_rect: (f32, f32, f32, f32),
    pub grip_rect: (f32, f32, f32, f32),
    pub shadow_btn: (f32, f32, f32, f32),
    pub bg_btn: (f32, f32, f32, f32),
    pub done_btn: (f32, f32, f32, f32),
    pub left_handle: (f32, f32, f32, f32),
    pub right_handle: (f32, f32, f32, f32),
    pub top_move_strip: (f32, f32, f32, f32),
}

pub struct OverlayState {
    pub hwnd: HWND,
    pub capture: ScreenCapture,
    pub d2d: Option<D2DContext>,
    pub bg_bitmap: Option<ID2D1Bitmap>,
    pub blur_bitmap: Option<ID2D1Bitmap>,
    pub blur_bitmaps: RefCell<HashMap<u32, ID2D1Bitmap>>,
    pub toolbar: Toolbar,
    pub history: DrawingHistory,

    // Mouse interaction states
    pub is_drawing: bool,
    pub is_dragging_toolbar: bool,
    pub drag_start_mouse: (f32, f32),
    pub drag_start_bar: (f32, f32),

    // Active tool data
    pub current_points: Vec<(f32, f32)>,
    pub draw_start: (f32, f32),
    pub draw_current: (f32, f32),
    pub curve_phase: CurvePhase,

    // Inline text box editing
    pub text_editor: Option<TextEditorState>,
    pub text_cursor_visible: bool,
    pub text_drag_mode: TextDragMode,
    pub text_drag_start_mouse: (f32, f32),
    pub text_drag_start_pos: (f32, f32),
    pub text_drag_start_width: f32,
    pub is_creating_text_box: bool,
    pub text_create_start: (f32, f32),
    pub hovered_text_zone: Option<TextHoverZone>,
    pub text_default_shadow: bool,
    pub text_default_background: bool,
    pub pending_dblclick: Option<PendingDoubleClick>,
    pub pre_click_snapshot: Option<(usize, usize, (f32, f32))>,

    // Snipping tool
    pub is_snipping: bool,
    pub snip_start: (f32, f32),
    pub snip_rect: Option<(f32, f32, f32, f32)>,
    pub hovered_snip_action: Option<SnipAction>,

    // Cursor handles
    pub h_cross: HCURSOR,
    pub h_arrow: HCURSOR,
    pub h_ibeam: HCURSOR,
    pub h_hand: HCURSOR,
    pub h_sizeall: HCURSOR,
    pub h_sizewe: HCURSOR,

    // Suppress toolbar rendering during screen capture export
    pub hide_toolbar_during_capture: bool,

    // On-screen HUD Toast notification
    pub toast_message: Option<String>,
    pub toast_until: std::time::Instant,

    // Custom color dragging & pipette
    pub is_dragging_hue: bool,
    pub is_dragging_lightness: bool,
    pub pipette_buffer: Option<Vec<u8>>,
    pub previous_tool_before_pipette: ToolMode,
    pub base_tool: ToolMode,
    pub active_spring_tool: Option<ToolMode>,
    pub held_tool_keys: Vec<(u32, ToolMode, std::time::Instant)>,
    pub ctrl_used_for_shortcut: bool,
    pub temp_settings: crate::settings::AppSettings,
    pub settings_tab: usize,
    pub rebinding_tool: Option<ToolMode>,
    pub active_modal: ActiveModal,
    pub hovered_modal_btn: Option<ModalButton>,
    pub blur_intensity: f32,
}

impl OverlayState {
    pub fn new(hwnd: HWND, capture: ScreenCapture) -> Self {
        let (h_cross, h_arrow, h_ibeam, h_hand, h_sizeall, h_sizewe) = unsafe {
            (
                LoadCursorW(None, IDC_CROSS).unwrap_or_default(),
                LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                LoadCursorW(None, IDC_IBEAM).unwrap_or_default(),
                LoadCursorW(None, IDC_HAND).unwrap_or_default(),
                LoadCursorW(None, IDC_SIZEALL).unwrap_or_default(),
                LoadCursorW(None, IDC_SIZEWE).unwrap_or_default(),
            )
        };

        let mut toolbar = Toolbar::new(capture.width as f32, capture.monitors.clone());
        let settings = crate::settings::get_settings();
        toolbar.language = settings.language;
        toolbar.thickness = settings.last_thickness;
        toolbar.set_color_rgb(settings.last_color);

        Self {
            hwnd,
            capture,
            d2d: None,
            bg_bitmap: None,
            blur_bitmap: None,
            blur_bitmaps: RefCell::new(HashMap::new()),
            toolbar,
            history: DrawingHistory::new(),
            is_drawing: false,
            is_dragging_toolbar: false,
            drag_start_mouse: (0.0, 0.0),
            drag_start_bar: (0.0, 0.0),
            current_points: Vec::new(),
            draw_start: (0.0, 0.0),
            draw_current: (0.0, 0.0),
            curve_phase: CurvePhase::Idle,
            text_editor: None,
            text_cursor_visible: true,
            text_drag_mode: TextDragMode::None,
            text_drag_start_mouse: (0.0, 0.0),
            text_drag_start_pos: (0.0, 0.0),
            text_drag_start_width: 360.0,
            is_creating_text_box: false,
            text_create_start: (0.0, 0.0),
            hovered_text_zone: None,
            text_default_shadow: true,
            text_default_background: false,
            pending_dblclick: None,
            pre_click_snapshot: None,
            is_snipping: false,
            snip_start: (0.0, 0.0),
            snip_rect: None,
            h_cross,
            h_arrow,
            h_ibeam,
            h_hand,
            h_sizeall,
            h_sizewe,
            hide_toolbar_during_capture: false,
            toast_message: None,
            toast_until: std::time::Instant::now(),
            hovered_snip_action: None,
            is_dragging_hue: false,
            is_dragging_lightness: false,
            pipette_buffer: None,
            previous_tool_before_pipette: ToolMode::Freehand,
            base_tool: ToolMode::Freehand,
            active_spring_tool: None,
            held_tool_keys: Vec::new(),
            ctrl_used_for_shortcut: false,
            temp_settings: settings,
            settings_tab: 0,
            rebinding_tool: None,
            active_modal: ActiveModal::None,
            hovered_modal_btn: None,
            blur_intensity: 0.40,
        }
    }

    /// Displays an on-screen Toast HUD notification centered on the active focused monitor
    pub fn show_toast(&mut self, msg: &str) {
        crate::toast::show_toast(msg);
    }

    /// Returns a cached Direct2D blurred bitmap for the requested intensity, or creates it on demand
    pub fn get_or_create_blur_bitmap(&self, d2d: &D2DContext, intensity: f32) -> Option<ID2D1Bitmap> {
        let key = (intensity.clamp(0.10, 1.00) * 100.0).round() as u32;
        if let Some(bmp) = self.blur_bitmaps.borrow().get(&key).cloned() {
            return Some(bmp);
        }

        let blur_pixels = crate::screen::generate_blur_pixels_with_intensity(
            &self.capture.pixels,
            self.capture.width as usize,
            self.capture.height as usize,
            intensity,
        );
        let new_bmp = d2d
            .create_bitmap_from_bgra(
                self.capture.width,
                self.capture.height,
                &blur_pixels,
            )
            .ok()?;
        self.blur_bitmaps.borrow_mut().insert(key, new_bmp.clone());
        Some(new_bmp)
    }

    /// Dynamically updates the blur intensity (0.10 to 1.00) and pre-warms the cache
    pub fn update_blur_intensity(&mut self, new_intensity: f32) {
        self.blur_intensity = new_intensity.clamp(0.10, 1.00);
        if let Some(d2d) = &self.d2d {
            let _ = self.get_or_create_blur_bitmap(d2d, self.blur_intensity);
        }
    }

    /// Handles tool switching events (e.g. resetting blur intensity to default 40%)
    pub fn on_tool_switched(&mut self, new_tool: ToolMode) {
        if new_tool == ToolMode::Blur {
            self.blur_intensity = 0.40;
            self.update_blur_intensity(0.40);
        }
    }

    pub fn commit_text_if_any(&mut self) {
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_TEXT_CARET);
        }
        self.text_drag_mode = TextDragMode::None;
        self.hovered_text_zone = None;

        if let Some(ed) = self.text_editor.take() {
            let trimmed = ed.text.trim_matches(|c| c == '\r' || c == ' ');
            // Keep internal newlines, trim trailing empty blank lines/whitespace if wholly empty
            if !ed.text.trim().is_empty() {
                let final_text = ed.text.trim_end().to_string();
                let action = DrawAction::Text {
                    pos: ed.pos,
                    width: ed.width,
                    text: if final_text.is_empty() { trimmed.to_string() } else { final_text },
                    color: ed.color,
                    font_size: ed.font_size,
                    has_shadow: ed.has_shadow,
                    has_background: ed.has_background,
                };
                if let Some(idx) = ed.insert_index {
                    let safe_idx = idx.min(self.history.actions.len());
                    self.history.actions.insert(safe_idx, action);
                    self.history.redo_stack.clear();
                } else {
                    self.history.push(action);
                }
            }
            if let Some(tool) = ed.restore_tool {
                self.toolbar.active_tool = tool;
            }
            if let Some(base) = ed.restore_base_tool {
                self.base_tool = base;
            }
        }
    }

    pub fn open_new_text_box(&mut self, mut pos: (f32, f32), raw_width: f32) {
        let canvas_x = pos.0 + self.capture.left as f32;
        let canvas_y = pos.1 + self.capture.top as f32;
        let (min_x, max_x) = self
            .capture
            .monitors
            .iter()
            .find(|m| {
                canvas_x >= m.x as f32
                    && canvas_x < (m.x + m.width) as f32
                    && canvas_y >= m.y as f32
                    && canvas_y < (m.y + m.height) as f32
            })
            .map(|m| {
                let ml = (m.x - self.capture.left) as f32;
                (ml + 10.0, ml + m.width as f32 - 10.0)
            })
            .unwrap_or((10.0, self.capture.width as f32 - 10.0));
        let max_w = (max_x - min_x).max(120.0);
        let width = raw_width.clamp(120.0, 1800.0_f32.min(max_w));
        pos.0 = pos.0.clamp(min_x, (max_x - width).max(min_x));
        let font_size = self.toolbar.thickness * 3.5 + 14.0;
        self.text_editor = Some(TextEditorState {
            pos,
            width,
            text: String::new(),
            cursor_idx: 0,
            select_all: false,
            color: self.toolbar.color,
            font_size,
            has_shadow: self.text_default_shadow,
            has_background: self.text_default_background,
            insert_index: None,
            restore_tool: None,
            restore_base_tool: None,
        });
        self.text_cursor_visible = true;
        self.text_drag_mode = TextDragMode::None;
        unsafe {
            let _ = SetTimer(self.hwnd, TIMER_TEXT_CARET, 530, None);
        }
    }

    pub fn open_existing_text_box(&mut self, action_idx: usize) {
        if action_idx >= self.history.actions.len() {
            return;
        }
        let removed = self.history.actions.remove(action_idx);
        if let DrawAction::Text {
            pos,
            width,
            text,
            color,
            font_size,
            has_shadow,
            has_background,
        } = removed
        {
            let prev_tool = self.toolbar.active_tool;
            let prev_base = self.base_tool;
            self.toolbar.set_color_rgb(color);
            self.toolbar.thickness = ((font_size - 14.0) / 3.5).clamp(1.0, 32.0);
            self.text_default_shadow = has_shadow;
            self.text_default_background = has_background;

            let restore_tool = if prev_tool != ToolMode::Text {
                Some(prev_tool)
            } else {
                None
            };
            let restore_base = if prev_base != ToolMode::Text {
                Some(prev_base)
            } else {
                None
            };

            let end_idx = text.len();
            self.text_editor = Some(TextEditorState {
                pos,
                width,
                text,
                cursor_idx: end_idx,
                select_all: false,
                color,
                font_size,
                has_shadow,
                has_background,
                insert_index: Some(action_idx),
                restore_tool,
                restore_base_tool: restore_base,
            });
            self.text_cursor_visible = true;
            self.text_drag_mode = TextDragMode::None;
            unsafe {
                let _ = SetTimer(self.hwnd, TIMER_TEXT_CARET, 530, None);
            }
        }
    }

    pub fn hit_text_index(&self, mx: f32, my: f32) -> Option<usize> {
        let d2d = self.d2d.as_ref()?;
        for (idx, action) in self.history.actions.iter().enumerate().rev() {
            if let DrawAction::Text { pos, width, text, font_size, .. } = action {
                let (w, h) = d2d.measure_text_box_size(text, *width, *font_size);
                if mx >= pos.0 - 4.0 && mx <= pos.0 + w + 4.0 && my >= pos.1 - 4.0 && my <= pos.1 + h + 4.0 {
                    return Some(idx);
                }
            }
        }
        None
    }

    pub fn get_text_editor_layout(&self) -> Option<TextEditorLayout> {
        let ed = self.text_editor.as_ref()?;
        let d2d = self.d2d.as_ref()?;
        let placeholder = self.toolbar.language.text_placeholder();
        let measure_str = if ed.text.is_empty() { placeholder } else { &ed.text };
        let (box_w, box_h) = d2d.measure_text_box_size(measure_str, ed.width, ed.font_size);
        let l = ed.pos.0;
        let t = ed.pos.1;
        let r = l + box_w;
        let b = t + box_h;

        let bar_w = 248.0;
        let bar_h = 28.0;
        let max_w = self.capture.width as f32;
        let bar_x = l.clamp(8.0, (max_w - bar_w - 8.0).max(8.0));
        let bar_y = if t >= bar_h + 14.0 { t - bar_h - 8.0 } else { b + 8.0 };

        let grip_rect = (bar_x + 2.0, bar_y + 2.0, bar_x + 30.0, bar_y + bar_h - 2.0);
        let shadow_btn = (bar_x + 34.0, bar_y + 3.0, bar_x + 114.0, bar_y + bar_h - 3.0);
        let bg_btn = (bar_x + 118.0, bar_y + 3.0, bar_x + 202.0, bar_y + bar_h - 3.0);
        let done_btn = (bar_x + 206.0, bar_y + 3.0, bar_x + bar_w - 3.0, bar_y + bar_h - 3.0);

        Some(TextEditorLayout {
            box_rect: (l, t, r, b),
            bar_rect: (bar_x, bar_y, bar_x + bar_w, bar_y + bar_h),
            grip_rect,
            shadow_btn,
            bg_btn,
            done_btn,
            left_handle: (l - 9.0, t, l + 7.0, b),
            right_handle: (r - 7.0, t, r + 9.0, b),
            top_move_strip: (l + 8.0, t - 7.0, r - 8.0, t + 5.0),
        })
    }

    pub fn hit_text_editor_zone(&self, mx: f32, my: f32) -> Option<TextHoverZone> {
        let lay = self.get_text_editor_layout()?;
        let in_rect = |rect: (f32, f32, f32, f32)| -> bool {
            mx >= rect.0 && mx <= rect.2 && my >= rect.1 && my <= rect.3
        };
        if in_rect(lay.done_btn) {
            return Some(TextHoverZone::DoneBtn);
        }
        if in_rect(lay.shadow_btn) {
            return Some(TextHoverZone::ShadowBtn);
        }
        if in_rect(lay.bg_btn) {
            return Some(TextHoverZone::BgBtn);
        }
        if in_rect(lay.grip_rect) {
            return Some(TextHoverZone::MoveGrip);
        }
        if in_rect(lay.left_handle) {
            return Some(TextHoverZone::ResizeLeft);
        }
        if in_rect(lay.right_handle) {
            return Some(TextHoverZone::ResizeRight);
        }
        if in_rect(lay.top_move_strip) {
            return Some(TextHoverZone::MoveGrip);
        }
        if in_rect(lay.box_rect) {
            return Some(TextHoverZone::InsideText);
        }
        None
    }

    /// Computes the exact layout and interactive regions for the snip action buttons
    pub fn layout_snip_bar(&self) -> Option<((f32, f32, f32, f32), Vec<(SnipAction, (f32, f32, f32, f32))>)> {
        let (sl, st, sr, sb) = self.snip_rect?;
        if self.is_snipping {
            return None;
        }

        let w_px = (sr - sl).abs().round();
        let h_px = (sb - st).abs().round();
        if w_px <= 15.0 || h_px <= 15.0 {
            return None;
        }

        let sw = self.capture.width as f32;
        let sh = self.capture.height as f32;

        let has_ocr = crate::ocr::is_ocr_supported();
        let bar_w = if has_ocr { 504.0 } else { 368.0 };
        let bar_h = 40.0;
        let bar_x = sl.clamp(10.0, sw - bar_w - 10.0);
        let bar_y = (sb + 8.0).min(sh - bar_h - 10.0);

        let btn_y = bar_y + 4.0;
        let btn_h = 32.0;

        let mut actions = Vec::new();
        let mut cur_x = bar_x + 6.0;

        // 1. Copy Image
        let w_copy = 84.0;
        actions.push((SnipAction::Copy, (cur_x, btn_y, cur_x + w_copy, btn_y + btn_h)));
        cur_x += w_copy + 4.0;

        // 2. Copy Text via OCR (if supported by Windows)
        if has_ocr {
            let w_ocr = 132.0;
            actions.push((SnipAction::CopyText, (cur_x, btn_y, cur_x + w_ocr, btn_y + btn_h)));
            cur_x += w_ocr + 4.0;
        }

        // 3. Save PNG
        let w_png = 84.0;
        actions.push((SnipAction::SavePng, (cur_x, btn_y, cur_x + w_png, btn_y + btn_h)));
        cur_x += w_png + 4.0;

        // 4. Save PDF
        let w_pdf = 84.0;
        actions.push((SnipAction::SavePdf, (cur_x, btn_y, cur_x + w_pdf, btn_y + btn_h)));
        cur_x += w_pdf + 4.0;

        // 5. Cancel
        let w_cancel = 84.0;
        actions.push((SnipAction::Cancel, (cur_x, btn_y, cur_x + w_cancel, btn_y + btn_h)));

        Some(((bar_x, bar_y, bar_x + bar_w, bar_y + bar_h), actions))
    }

    /// Checks if mouse coordinates are over the floating snip action bar
    pub fn is_over_snip_bar(&self, mx: f32, my: f32) -> bool {
        if let Some((bar_rect, _)) = self.layout_snip_bar() {
            mx >= bar_rect.0 && mx <= bar_rect.2 && my >= bar_rect.1 && my <= bar_rect.3
        } else {
            false
        }
    }

    /// Renders custom brush cursor indicator representing size and color:
    /// - Small thickness (<= 5px): Colored '+' crosshair with size representation
    /// - Larger thickness (> 5px): Sized colored dot/circle showing exact stroke width
    pub fn render_brush_cursor(&self, d2d: &D2DContext) {
        let (mx, my) = self.draw_current;

        // Do not render brush cursor over text editor, toolbar, popups or snip controls
        if self.text_editor.is_some()
            || self.toolbar.is_inside(mx, my)
            || self.is_over_snip_bar(mx, my)
        {
            return;
        }

        // Only render for drawing tools (not Text or Snip)
        if !matches!(
            self.toolbar.active_tool,
            ToolMode::Freehand
                | ToolMode::Line
                | ToolMode::Rectangle
                | ToolMode::FilledRectangle
                | ToolMode::Circle
                | ToolMode::Arrow
                | ToolMode::NumberedBadge
                | ToolMode::Curve
                | ToolMode::Blur
        ) {
            return;
        }

        let th = self.toolbar.thickness;
        let col = if self.toolbar.active_tool == ToolMode::Blur {
            (0.2, 0.7, 1.0, 0.95)
        } else {
            (
                (self.toolbar.color.0 as f32) / 255.0,
                (self.toolbar.color.1 as f32) / 255.0,
                (self.toolbar.color.2 as f32) / 255.0,
                0.95,
            )
        };

        if th <= 5.0 {
            // "kis méret esetében egy szines + ami a méretet reprezentálja"
            let arm = (th * 1.5 + 4.0).clamp(6.0, 11.0);
            let stroke_w = (th * 0.75).clamp(1.2, 2.4);

            // Subtle high-contrast shadow behind crosshair
            d2d.draw_line(mx - arm, my, mx + arm, my, (0.0, 0.0, 0.0, 0.50), stroke_w + 1.2);
            d2d.draw_line(mx, my - arm, mx, my + arm, (0.0, 0.0, 0.0, 0.50), stroke_w + 1.2);

            // Colored crosshair arms representing active color and size
            d2d.draw_line(mx - arm, my, mx + arm, my, col, stroke_w);
            d2d.draw_line(mx, my - arm, mx, my + arm, col, stroke_w);

            // Center targeting point
            let dot_r = (th * 0.5).clamp(1.2, 2.5);
            d2d.fill_ellipse(mx, my, dot_r, dot_r, (1.0, 1.0, 1.0, 0.95));
        } else {
            // "egy kis pont jelenjen meg ... ami a méretet reprezentálja"
            let r = th / 2.0;

            // Semi-transparent colored brush preview
            d2d.fill_ellipse(mx, my, r, r, (col.0, col.1, col.2, 0.35));

            // Outer dark shadow ring for high contrast
            d2d.draw_ellipse(mx, my, r + 0.8, r + 0.8, (0.0, 0.0, 0.0, 0.45), 1.0);

            // Crisp colored ring representing exact brush perimeter
            d2d.draw_ellipse(mx, my, r, r, col, 1.5);

            // Inner white highlight ring for dark backgrounds
            if r > 5.0 {
                d2d.draw_ellipse(mx, my, (r - 1.2).max(1.0), (r - 1.2).max(1.0), (1.0, 1.0, 1.0, 0.70), 0.8);
            }

            // Center targeting dot
            d2d.fill_ellipse(mx, my, 1.5, 1.5, (1.0, 1.0, 1.0, 0.95));
            d2d.draw_ellipse(mx, my, 1.5, 1.5, (0.0, 0.0, 0.0, 0.6), 0.8);
        }
    }

    pub fn sample_color_at(&self, mx: f32, my: f32) -> (u8, u8, u8) {
        let w = self.capture.width as usize;
        let h = self.capture.height as usize;
        let px = mx.round().clamp(0.0, (w.saturating_sub(1)) as f32) as usize;
        let py = my.round().clamp(0.0, (h.saturating_sub(1)) as f32) as usize;
        let idx = (py * w + px) * 4;

        if let Some(buf) = &self.pipette_buffer {
            if idx + 2 < buf.len() {
                let b = buf[idx];
                let g = buf[idx + 1];
                let r = buf[idx + 2];
                return (r, g, b);
            }
        }
        if idx + 2 < self.capture.pixels.len() {
            let b = self.capture.pixels[idx];
            let g = self.capture.pixels[idx + 1];
            let r = self.capture.pixels[idx + 2];
            return (r, g, b);
        }
        (255, 255, 255)
    }

    pub fn render_pipette_loupe(&self, d2d: &D2DContext) {
        let (mx, my) = self.draw_current;
        let (r, g, b) = self.sample_color_at(mx, my);
        let cr = (r as f32) / 255.0;
        let cg = (g as f32) / 255.0;
        let cb = (b as f32) / 255.0;

        // 1. Crosshair at cursor point
        let ch_sz = 10.0;
        d2d.draw_line(mx - ch_sz, my, mx + ch_sz, my, (0.0, 0.0, 0.0, 0.8), 2.5);
        d2d.draw_line(mx, my - ch_sz, mx, my + ch_sz, (0.0, 0.0, 0.0, 0.8), 2.5);
        d2d.draw_line(mx - ch_sz, my, mx + ch_sz, my, (1.0, 1.0, 1.0, 1.0), 1.2);
        d2d.draw_line(mx, my - ch_sz, mx, my + ch_sz, (1.0, 1.0, 1.0, 1.0), 1.2);
        d2d.fill_ellipse(mx, my, 2.0, 2.0, (cr, cg, cb, 1.0));
        d2d.draw_ellipse(mx, my, 2.0, 2.0, (0.0, 0.0, 0.0, 0.9), 1.0);

        // 2. Loupe position (prevent clipping off edges)
        let sw = self.capture.width as f32;
        let sh = self.capture.height as f32;
        let mut lx = mx + 24.0;
        let mut ly = my - 70.0;
        if lx + 120.0 > sw {
            lx = mx - 130.0;
        }
        if ly < 20.0 {
            ly = my + 30.0;
        }
        if ly + 90.0 > sh {
            ly = sh - 95.0;
        }

        let radius = 24.0;
        let loupe_cx = lx + 55.0;
        let loupe_cy = ly + radius;

        // Drop shadow
        d2d.fill_ellipse(loupe_cx, loupe_cy + 2.0, radius + 2.0, radius + 2.0, (0.0, 0.0, 0.0, 0.40));
        // Outer dark casing
        d2d.fill_ellipse(loupe_cx, loupe_cy, radius, radius, (0.09, 0.11, 0.15, 0.96));
        // Outer white highlight ring
        d2d.draw_ellipse(loupe_cx, loupe_cy, radius, radius, (1.0, 1.0, 1.0, 0.85), 2.0);
        // Inner sampled color disc
        d2d.fill_ellipse(loupe_cx, loupe_cy, radius - 3.5, radius - 3.5, (cr, cg, cb, 1.0));
        d2d.draw_ellipse(loupe_cx, loupe_cy, radius - 3.5, radius - 3.5, (0.0, 0.0, 0.0, 0.35), 1.0);

        // 3. Information Pill below loupe
        let pill_w = 110.0;
        let pill_h = 32.0;
        let pill_l = loupe_cx - pill_w / 2.0;
        let pill_t = loupe_cy + radius + 4.0;
        let pill_r = pill_l + pill_w;
        let pill_b = pill_t + pill_h;

        d2d.fill_rounded_rectangle(pill_l - 1.0, pill_t + 1.0, pill_r + 1.0, pill_b + 2.0, 7.0, (0.0, 0.0, 0.0, 0.40));
        d2d.fill_rounded_rectangle(pill_l, pill_t, pill_r, pill_b, 7.0, (0.09, 0.11, 0.15, 0.96));
        d2d.draw_rounded_rectangle(pill_l, pill_t, pill_r, pill_b, 7.0, (1.0, 1.0, 1.0, 0.20), 1.0);

        let hex_str = format!("#{:02X}{:02X}{:02X}", r, g, b);
        d2d.draw_text_simple(&hex_str, pill_l, pill_t + 2.0, pill_r, pill_t + 17.0, 11.5, (1.0, 1.0, 1.0, 1.0), true, true);
        let rgb_str = format!("RGB({}, {}, {})", r, g, b);
        d2d.draw_text_simple(&rgb_str, pill_l, pill_t + 17.0, pill_r, pill_b - 1.0, 9.5, (0.75, 0.78, 0.84, 1.0), false, true);
    }

    pub fn refresh_screen_capture(&mut self) {
        self.capture = capture_screen();
        self.toolbar.monitors = self.capture.monitors.clone();
        self.toolbar.screen_width = self.capture.width as f32;
        self.blur_bitmaps.borrow_mut().clear();
        if let Some(d2d) = &self.d2d {
            self.bg_bitmap = d2d
                .create_bitmap_from_bgra(self.capture.width, self.capture.height, &self.capture.pixels)
                .ok();
            self.blur_bitmap = d2d
                .create_bitmap_from_bgra(
                    self.capture.width,
                    self.capture.height,
                    &self.capture.blur_pixels,
                )
                .ok();
            if let Some(bmp) = &self.blur_bitmap {
                self.blur_bitmaps.borrow_mut().insert(40, bmp.clone());
            }
        }
    }

    /// Captures the rendered Direct2D window back-buffer into a BGRA buffer
    pub fn capture_rendered_canvas(&mut self) -> Vec<u8> {
        self.hide_toolbar_during_capture = true;
        self.render();
        unsafe {
            let _ = UpdateWindow(self.hwnd);
        }
        self.hide_toolbar_during_capture = false;

        unsafe {
            let w = self.capture.width;
            let h = self.capture.height;
            let x = self.capture.left;
            let y = self.capture.top;

            let hdc_screen = GetDC(None);
            let hdc_mem = CreateCompatibleDC(hdc_screen);
            let h_bmp = CreateCompatibleBitmap(hdc_screen, w as i32, h as i32);
            let h_old = SelectObject(hdc_mem, h_bmp);

            let _ = BitBlt(
                hdc_mem,
                0,
                0,
                w as i32,
                h as i32,
                hdc_screen,
                x,
                y,
                SRCCOPY | CAPTUREBLT,
            );

            let mut bmi: BITMAPINFO = mem::zeroed();
            bmi.bmiHeader.biSize = mem::size_of::<BITMAPINFOHEADER>() as u32;
            bmi.bmiHeader.biWidth = w as i32;
            bmi.bmiHeader.biHeight = -(h as i32);
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = BI_RGB.0;

            let total_pixels = (w as usize) * (h as usize);
            let mut pixels = vec![0u8; total_pixels * 4];
            GetDIBits(
                hdc_mem,
                h_bmp,
                0,
                h,
                Some(pixels.as_mut_ptr() as *mut _),
                &mut bmi,
                DIB_RGB_COLORS,
            );

            // Ensure 100% opaque alpha channel on all pixels
            for i in 0..total_pixels {
                pixels[i * 4 + 3] = 255;
            }

            SelectObject(hdc_mem, h_old);
            let _ = DeleteObject(h_bmp);
            let _ = DeleteDC(hdc_mem);
            ReleaseDC(None, hdc_screen);

            // Fallback to initial capture pixels if screen capture returned empty
            let has_content = pixels.iter().any(|&b| b != 0);
            if !has_content && self.capture.pixels.len() == pixels.len() {
                pixels.copy_from_slice(&self.capture.pixels);
            }

            // Re-render overlay with toolbar and snip UI
            self.render();

            pixels
        }
    }

    /// Exports a specific monitor (or virtual desktop) to PNG, PDF, or Clipboard
    pub fn export_display_action(&mut self, monitor_idx: usize, format: &str) {
        let full_bgra = self.capture_rendered_canvas();
        let full_w = self.capture.width;
        let full_h = self.capture.height;
        let lang = self.toolbar.language;

        let (crop_x, crop_y, crop_w, crop_h, label) = if monitor_idx == usize::MAX {
            (0, 0, full_w, full_h, lang.default_desktop_name().to_string())
        } else if let Some(m) = self.capture.monitors.iter().find(|m| m.index == monitor_idx) {
            let cx = (m.x - self.capture.left).max(0) as u32;
            let cy = (m.y - self.capture.top).max(0) as u32;
            (cx, cy, m.width as u32, m.height as u32, lang.default_display_name_prefix(m.index))
        } else {
            (0, 0, full_w, full_h, lang.default_desktop_name().to_string())
        };

        let cropped_bgra = crop_bgra(&full_bgra, full_w, full_h, crop_x, crop_y, crop_w, crop_h);

        match format {
            "clipboard" => {
                if copy_bgra_to_clipboard(self.hwnd, crop_w, crop_h, &cropped_bgra) {
                    self.show_toast(lang.toast_display_copied());
                }
            }
            "png" => {
                let rgba = bgra_to_rgba(&cropped_bgra);
                let default_name = format!("{}_{}.png", label, chrono_timestamp());
                let anchor = create_anchor_for_monitor_by_cursor(&self.capture, self.hwnd);
                let saved = save_png_dialog(anchor, &default_name, crop_w, crop_h, &rgba);
                unsafe { let _ = windows::Win32::UI::WindowsAndMessaging::DestroyWindow(anchor); }
                if saved.is_some() {
                    self.show_toast(lang.toast_display_saved_png());
                }
            }
            "pdf" => {
                let rgba = bgra_to_rgba(&cropped_bgra);
                let default_name = format!("{}_{}.pdf", label, chrono_timestamp());
                let anchor = create_anchor_for_monitor_by_cursor(&self.capture, self.hwnd);
                let saved = save_pdf_dialog(anchor, &default_name, crop_w, crop_h, &rgba);
                unsafe { let _ = windows::Win32::UI::WindowsAndMessaging::DestroyWindow(anchor); }
                if saved.is_some() {
                    self.show_toast(lang.toast_display_saved_pdf());
                }
            }
            _ => {}
        }
    }

    pub fn render(&mut self) {
        let d2d = match &self.d2d {
            Some(d) => d,
            None => return,
        };

        d2d.begin_draw();

        // 1. Draw Canvas Background
        match self.toolbar.canvas_mode {
            CanvasMode::Transparent => {
                if let Some(bmp) = &self.bg_bitmap {
                    d2d.draw_bitmap(bmp, 0.0, 0.0, self.capture.width as f32, self.capture.height as f32, 1.0);
                } else {
                    d2d.clear(0.0, 0.0, 0.0, 1.0);
                }
            }
            CanvasMode::Blurred => {
                if let Some(bmp) = &self.blur_bitmap {
                    d2d.draw_bitmap(bmp, 0.0, 0.0, self.capture.width as f32, self.capture.height as f32, 1.0);
                } else {
                    d2d.clear(0.1, 0.12, 0.15, 1.0);
                }
            }
            CanvasMode::Whiteboard => {
                d2d.clear(1.0, 1.0, 1.0, 1.0);
            }
            CanvasMode::Blackboard => {
                d2d.clear(0.08, 0.09, 0.11, 1.0);
            }
        }

        // 2. Render Committed Drawing Actions
        for action in &self.history.actions {
            self.render_action(d2d, action);
        }

        // 3. Render Live Interactive Preview
        if self.is_drawing {
            let col = (
                (self.toolbar.color.0 as f32) / 255.0,
                (self.toolbar.color.1 as f32) / 255.0,
                (self.toolbar.color.2 as f32) / 255.0,
                self.toolbar.opacity,
            );
            let th = self.toolbar.thickness;

            match self.toolbar.active_tool {
                ToolMode::Freehand => {
                    d2d.draw_polyline(&self.current_points, col, th);
                }
                ToolMode::Line => {
                    d2d.draw_line(self.draw_start.0, self.draw_start.1, self.draw_current.0, self.draw_current.1, col, th);
                }
                ToolMode::Rectangle => {
                    let l = self.draw_start.0.min(self.draw_current.0);
                    let t = self.draw_start.1.min(self.draw_current.1);
                    let r = self.draw_start.0.max(self.draw_current.0);
                    let b = self.draw_start.1.max(self.draw_current.1);
                    d2d.draw_rectangle(l, t, r, b, col, th);
                }
                ToolMode::FilledRectangle => {
                    let l = self.draw_start.0.min(self.draw_current.0);
                    let t = self.draw_start.1.min(self.draw_current.1);
                    let r = self.draw_start.0.max(self.draw_current.0);
                    let b = self.draw_start.1.max(self.draw_current.1);
                    d2d.fill_rectangle(l, t, r, b, col);
                    let border_col = (col.0, col.1, col.2, (col.3 + 0.2).min(1.0));
                    d2d.draw_rectangle(l, t, r, b, border_col, 1.0);
                }
                ToolMode::Circle => {
                    let cx = (self.draw_start.0 + self.draw_current.0) / 2.0;
                    let cy = (self.draw_start.1 + self.draw_current.1) / 2.0;
                    let rx = (self.draw_current.0 - self.draw_start.0).abs() / 2.0;
                    let ry = (self.draw_current.1 - self.draw_start.1).abs() / 2.0;
                    d2d.draw_ellipse(cx, cy, rx, ry, col, th);
                }
                ToolMode::Arrow => {
                    d2d.draw_arrow(self.draw_start.0, self.draw_start.1, self.draw_current.0, self.draw_current.1, col, th);
                }
                ToolMode::NumberedBadge => {
                    // NUMBERED ARROW LIVE PREVIEW
                    let dx = self.draw_current.0 - self.draw_start.0;
                    let dy = self.draw_current.1 - self.draw_start.1;
                    let dist = (dx * dx + dy * dy).sqrt();

                    let radius = (th * 0.75 + 7.5).clamp(9.0, 18.0);
                    if dist > radius + 4.0 {
                        d2d.draw_arrow(self.draw_start.0, self.draw_start.1, self.draw_current.0, self.draw_current.1, col, th);
                    }

                    // Number badge at arrow start
                    self.render_badge(d2d, self.draw_start.0, self.draw_start.1, self.history.next_number, col, th);
                }
                ToolMode::Curve => {
                    // PHASE 1 LIVE LINE PREVIEW
                    d2d.draw_line(self.draw_start.0, self.draw_start.1, self.draw_current.0, self.draw_current.1, col, th);
                    d2d.fill_ellipse(self.draw_start.0, self.draw_start.1, 4.0, 4.0, (1.0, 1.0, 1.0, 0.8));
                    d2d.fill_ellipse(self.draw_current.0, self.draw_current.1, 4.0, 4.0, (1.0, 1.0, 1.0, 0.8));
                }
                ToolMode::Blur => {
                    let l = self.draw_start.0.min(self.draw_current.0);
                    let t = self.draw_start.1.min(self.draw_current.1);
                    let r = self.draw_start.0.max(self.draw_current.0);
                    let b = self.draw_start.1.max(self.draw_current.1);
                    if let Some(blur_bmp) = self.get_or_create_blur_bitmap(d2d, self.blur_intensity) {
                        d2d.draw_bitmap_crop(&blur_bmp, l, t, r, b, l, t, r, b, 1.0);
                    }
                    d2d.draw_rectangle(l, t, r, b, (0.04, 0.52, 1.0, 0.7), 1.5);
                }
                _ => {}
            }
        }

        // Live preview for Curve bending (Phase 2)
        if let CurvePhase::Bending { start, end } = self.curve_phase {
            let col = (
                (self.toolbar.color.0 as f32) / 255.0,
                (self.toolbar.color.1 as f32) / 255.0,
                (self.toolbar.color.2 as f32) / 255.0,
                self.toolbar.opacity,
            );
            // In quadratic Bezier, to pass directly through mouse cursor:
            let ctrl_x = 2.0 * self.draw_current.0 - 0.5 * (start.0 + end.0);
            let ctrl_y = 2.0 * self.draw_current.1 - 0.5 * (start.1 + end.1);

            d2d.draw_quadratic_curve(start.0, start.1, ctrl_x, ctrl_y, end.0, end.1, col, self.toolbar.thickness);

            // Anchor points
            d2d.fill_ellipse(start.0, start.1, 4.0, 4.0, (1.0, 1.0, 1.0, 0.8));
            d2d.fill_ellipse(end.0, end.1, 4.0, 4.0, (1.0, 1.0, 1.0, 0.8));
            d2d.fill_ellipse(self.draw_current.0, self.draw_current.1, 3.0, 3.0, (0.04, 0.52, 1.0, 0.9));
        }

        // Live preview for Drag-to-Create TextBox
        if self.is_creating_text_box {
            let dx = (self.draw_current.0 - self.text_create_start.0).abs();
            let dy = (self.draw_current.1 - self.text_create_start.1).abs();
            if dx >= 10.0 || dy >= 10.0 {
                let l = self.text_create_start.0.min(self.draw_current.0);
                let t = self.text_create_start.1.min(self.draw_current.1);
                let w = dx.max(120.0);
                let h = (self.toolbar.thickness * 3.5 + 14.0) * 1.35 + 12.0;
                d2d.fill_rounded_rectangle(l, t, l + w, t + h, 6.0, (0.04, 0.52, 1.0, 0.14));
                d2d.draw_rounded_rectangle(l, t, l + w, t + h, 6.0, (0.22, 0.74, 0.97, 0.85), 1.5);
            }
        }

        // 4. Render Active Inline Text Box Editing
        if let Some(ed) = &self.text_editor {
            let allow_desktop_blur = matches!(
                self.toolbar.canvas_mode,
                CanvasMode::Transparent | CanvasMode::Blurred
            );
            let blur_bmp = if ed.has_background && allow_desktop_blur {
                self.get_or_create_blur_bitmap(d2d, 0.45)
            } else {
                None
            };
            let col = (
                (ed.color.0 as f32) / 255.0,
                (ed.color.1 as f32) / 255.0,
                (ed.color.2 as f32) / 255.0,
                1.0,
            );
            let placeholder = self.toolbar.language.text_placeholder();

            if ed.select_all && !ed.text.is_empty() {
                let (bw, bh) = d2d.measure_text_box_size(&ed.text, ed.width, ed.font_size);
                d2d.fill_rounded_rectangle(
                    ed.pos.0 + 4.0,
                    ed.pos.1 + 3.0,
                    ed.pos.0 + bw - 4.0,
                    ed.pos.1 + bh - 3.0,
                    5.0,
                    (0.04, 0.52, 1.0, 0.28),
                );
            }

            let (_bw, _bh) = d2d.draw_text_box_content(
                &ed.text,
                ed.pos,
                ed.width,
                col,
                ed.font_size,
                ed.has_shadow,
                ed.has_background,
                blur_bmp.as_ref(),
                Some(placeholder),
            );

            if !self.hide_toolbar_during_capture {
                if let Some(lay) = self.get_text_editor_layout() {
                    let (l, t, r, b) = lay.box_rect;

                    // Outer active editing frame
                    d2d.draw_rounded_rectangle(l, t, r, b, 8.0, (0.22, 0.74, 0.97, 0.85), 1.5);

                    // Left & Right resize pill handles
                    let mid_y = (t + b) / 2.0;
                    let draw_side_handle = |cx: f32, hovered: bool| {
                        let hcol = if hovered { (0.22, 0.74, 0.97, 1.0) } else { (1.0, 1.0, 1.0, 0.95) };
                        d2d.fill_rounded_rectangle(cx - 3.5, mid_y - 11.0, cx + 3.5, mid_y + 11.0, 3.5, hcol);
                        d2d.draw_rounded_rectangle(cx - 3.5, mid_y - 11.0, cx + 3.5, mid_y + 11.0, 3.5, (0.04, 0.52, 1.0, 1.0), 1.2);
                    };
                    draw_side_handle(l, self.hovered_text_zone == Some(TextHoverZone::ResizeLeft) || self.text_drag_mode == TextDragMode::ResizingLeft);
                    draw_side_handle(r, self.hovered_text_zone == Some(TextHoverZone::ResizeRight) || self.text_drag_mode == TextDragMode::ResizingRight);

                    // Floating mini-bar (Move Grip + Shadow toggle + Blur Backdrop toggle + Done)
                    let (bx1, by1, bx2, by2) = lay.bar_rect;
                    d2d.fill_rounded_rectangle(bx1, by1, bx2, by2, 8.0, (0.09, 0.11, 0.16, 0.94));
                    d2d.draw_rounded_rectangle(bx1, by1, bx2, by2, 8.0, (1.0, 1.0, 1.0, 0.22), 1.0);

                    // Move grip
                    let gx1 = lay.grip_rect.0;
                    let gy1 = lay.grip_rect.1;
                    let gx2 = lay.grip_rect.2;
                    let gy2 = lay.grip_rect.3;
                    if self.hovered_text_zone == Some(TextHoverZone::MoveGrip) || self.text_drag_mode == TextDragMode::MovingBox {
                        d2d.fill_rounded_rectangle(gx1, gy1, gx2, gy2, 5.0, (1.0, 1.0, 1.0, 0.15));
                    }
                    d2d.draw_move_grip_icon((gx1 + gx2) / 2.0, (gy1 + gy2) / 2.0, (0.78, 0.84, 0.92, 1.0));

                    // Shadow toggle button
                    let sh_r = lay.shadow_btn;
                    let sh_hov = self.hovered_text_zone == Some(TextHoverZone::ShadowBtn);
                    let sh_bg = if ed.has_shadow {
                        if sh_hov { (0.04, 0.52, 1.0, 0.95) } else { (0.04, 0.52, 1.0, 0.78) }
                    } else if sh_hov {
                        (1.0, 1.0, 1.0, 0.15)
                    } else {
                        (1.0, 1.0, 1.0, 0.05)
                    };
                    d2d.fill_rounded_rectangle(sh_r.0, sh_r.1, sh_r.2, sh_r.3, 5.0, sh_bg);
                    d2d.draw_text_simple(
                        self.toolbar.language.text_shadow_label(),
                        sh_r.0,
                        sh_r.1,
                        sh_r.2,
                        sh_r.3,
                        11.0,
                        if ed.has_shadow { (1.0, 1.0, 1.0, 1.0) } else { (0.78, 0.82, 0.88, 1.0) },
                        ed.has_shadow,
                        true,
                    );

                    // Backdrop (Blur) toggle button
                    let bg_r = lay.bg_btn;
                    let bg_hov = self.hovered_text_zone == Some(TextHoverZone::BgBtn);
                    let bg_fill = if ed.has_background {
                        if bg_hov { (0.04, 0.52, 1.0, 0.95) } else { (0.04, 0.52, 1.0, 0.78) }
                    } else if bg_hov {
                        (1.0, 1.0, 1.0, 0.15)
                    } else {
                        (1.0, 1.0, 1.0, 0.05)
                    };
                    d2d.fill_rounded_rectangle(bg_r.0, bg_r.1, bg_r.2, bg_r.3, 5.0, bg_fill);
                    d2d.draw_text_simple(
                        self.toolbar.language.text_bg_label(),
                        bg_r.0,
                        bg_r.1,
                        bg_r.2,
                        bg_r.3,
                        11.0,
                        if ed.has_background { (1.0, 1.0, 1.0, 1.0) } else { (0.78, 0.82, 0.88, 1.0) },
                        ed.has_background,
                        true,
                    );

                    // Done button
                    let dn_r = lay.done_btn;
                    let dn_hov = self.hovered_text_zone == Some(TextHoverZone::DoneBtn);
                    let dn_fill = if dn_hov { (0.16, 0.72, 0.36, 0.95) } else { (0.16, 0.72, 0.36, 0.75) };
                    d2d.fill_rounded_rectangle(dn_r.0, dn_r.1, dn_r.2, dn_r.3, 5.0, dn_fill);
                    d2d.draw_checkmark_icon((dn_r.0 + dn_r.2) / 2.0, (dn_r.1 + dn_r.3) / 2.0, 6.0, (1.0, 1.0, 1.0, 1.0), 1.8);

                    // Blinking caret at exact wrapped position
                    if self.text_cursor_visible {
                        let (cx, cy, ch) = d2d.caret_rect_in_text_box(&ed.text, ed.width, ed.font_size, ed.cursor_idx);
                        d2d.draw_line(
                            l + cx,
                            t + cy + 1.0,
                            l + cx,
                            t + cy + ch - 1.0,
                            (col.0, col.1, col.2, 0.95),
                            2.0,
                        );
                    }
                }
            }
        }

        // 5. Render Snipping Tool Overlay
        if !self.hide_toolbar_during_capture && self.toolbar.active_tool == ToolMode::Snip {
            self.render_snip_overlay(d2d);
        }

        // 6. Render Floating Toolbar
        if !self.hide_toolbar_during_capture {
            self.toolbar.can_undo = !self.history.actions.is_empty();
            self.toolbar.can_redo = !self.history.redo_stack.is_empty();
            self.toolbar.render(d2d);
        }

        // 7. Render Pipette Loupe (if in pipette eyedropper mode)
        if !self.hide_toolbar_during_capture && self.toolbar.active_tool == ToolMode::Pipette {
            self.render_pipette_loupe(d2d);
        }

        // 8. Render Custom Brush Cursor Indicator (Small colored + or sized dot)
        if !self.hide_toolbar_during_capture && self.toolbar.active_tool != ToolMode::Pipette {
            self.render_brush_cursor(d2d);
        }

        // 9. Render In-App Modal Dialog (Help / Settings / About)
        if !self.hide_toolbar_during_capture {
            match self.active_modal {
                ActiveModal::Help => self.render_help_modal(d2d),
                ActiveModal::Settings => self.render_settings_modal(d2d),
                ActiveModal::About => self.render_about_modal(d2d),
                ActiveModal::None => {}
            }
        }

        let _ = d2d.end_draw();
    }

    pub fn get_active_monitor_rect(&self) -> (f32, f32, f32, f32) {
        let mut cursor_pt = windows::Win32::Foundation::POINT { x: 0, y: 0 };
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut cursor_pt);
        }
        let active_mon = self.capture.monitors.iter().find(|m| {
            cursor_pt.x >= m.x && cursor_pt.x < m.x + m.width &&
            cursor_pt.y >= m.y && cursor_pt.y < m.y + m.height
        }).or_else(|| self.capture.monitors.first());

        if let Some(m) = active_mon {
            ((m.x - self.capture.left) as f32, (m.y - self.capture.top) as f32, m.width as f32, m.height as f32)
        } else {
            (0.0, 0.0, self.capture.width as f32, self.capture.height as f32)
        }
    }

    pub fn get_modal_layout(&self) -> Option<((f32, f32, f32, f32), (f32, f32, f32, f32), (f32, f32, f32, f32))> {
        let (mon_x, mon_y, mon_w, mon_h) = self.get_active_monitor_rect();

        match self.active_modal {
            ActiveModal::None => None,
            ActiveModal::Help => {
                let mw = 680.0;
                let mh = 550.0;
                let mx = (mon_x + (mon_w - mw) / 2.0).max(mon_x + 10.0);
                let my = (mon_y + (mon_h - mh) / 2.0).max(mon_y + 10.0);

                let card_rect = (mx, my, mx + mw, my + mh);
                let close_btn = (mx + mw - 38.0, my + 10.0, mx + mw - 10.0, my + 38.0);
                let action_btn = (mx + (mw - 130.0) / 2.0, my + mh - 42.0, mx + (mw + 130.0) / 2.0, my + mh - 12.0);

                Some((card_rect, close_btn, action_btn))
            }
            ActiveModal::Settings => {
                let mw = 640.0;
                let mh = 630.0;
                let mx = (mon_x + (mon_w - mw) / 2.0).max(mon_x + 10.0);
                let my = (mon_y + (mon_h - mh) / 2.0).max(mon_y + 10.0);

                let card_rect = (mx, my, mx + mw, my + mh);
                let close_btn = (mx + mw - 38.0, my + 10.0, mx + mw - 10.0, my + 38.0);
                let action_btn = (mx + (mw - 180.0) / 2.0, my + mh - 44.0, mx + (mw + 180.0) / 2.0, my + mh - 12.0);

                Some((card_rect, close_btn, action_btn))
            }
            ActiveModal::About => {
                let mw = 460.0;
                let mh = 290.0;
                let mx = (mon_x + (mon_w - mw) / 2.0).max(mon_x + 10.0);
                let my = (mon_y + (mon_h - mh) / 2.0).max(mon_y + 10.0);

                let card_rect = (mx, my, mx + mw, my + mh);
                let close_btn = (mx + mw - 38.0, my + 10.0, mx + mw - 10.0, my + 38.0);
                let action_btn = (mx + (mw - 130.0) / 2.0, my + mh - 42.0, mx + (mw + 130.0) / 2.0, my + mh - 12.0);

                Some((card_rect, close_btn, action_btn))
            }
        }
    }

    fn render_help_modal(&self, d2d: &D2DContext) {
        let (card, close, act) = match self.get_modal_layout() {
            Some(l) => l,
            None => return,
        };

        let (mx, my, mx2, my2) = card;
        let mw = mx2 - mx;
        let lang = self.temp_settings.language;

        // 1. Semi-transparent dark overlay dimming
        d2d.fill_rectangle(0.0, 0.0, self.capture.width as f32, self.capture.height as f32, (0.0, 0.0, 0.0, 0.55));

        // 2. Drop shadows
        d2d.fill_rounded_rectangle(mx - 4.0, my + 4.0, mx2 + 4.0, my2 + 12.0, 16.0, (0.0, 0.0, 0.0, 0.45));
        d2d.fill_rounded_rectangle(mx - 2.0, my + 2.0, mx2 + 2.0, my2 + 6.0, 16.0, (0.0, 0.0, 0.0, 0.30));

        // 3. Card body: dark frosted glass
        d2d.fill_rounded_rectangle(mx, my, mx2, my2, 16.0, (0.10, 0.12, 0.16, 0.97));
        d2d.draw_rounded_rectangle(mx, my, mx2, my2, 16.0, (1.0, 1.0, 1.0, 0.16), 1.2);

        // 4. Header title & close button
        d2d.draw_help_book_icon(mx + 30.0, my + 25.0, (0.22, 0.74, 0.97, 1.0), 1.6);
        d2d.draw_text_simple(lang.help_title(), mx + 44.0, my + 12.0, mx + mw - 50.0, my + 38.0, 15.0, (1.0, 1.0, 1.0, 1.0), true, false);

        let is_close_hov = self.hovered_modal_btn == Some(ModalButton::Close);
        let close_cx = (close.0 + close.2) / 2.0;
        let close_cy = (close.1 + close.3) / 2.0;
        if is_close_hov {
            d2d.fill_rounded_rectangle(close.0, close.1, close.2, close.3, 7.0, (1.0, 0.23, 0.19, 0.85));
            d2d.draw_close_icon(close_cx, close_cy, 4.5, (1.0, 1.0, 1.0, 1.0), 1.8);
        } else {
            d2d.draw_close_icon(close_cx, close_cy, 4.5, (0.75, 0.77, 0.80, 1.0), 1.6);
        }

        // Header separator
        d2d.draw_line(mx + 16.0, my + 46.0, mx + mw - 16.0, my + 46.0, (1.0, 1.0, 1.0, 0.12), 1.0);

        // Content Lines
        let left_x = mx + 22.0;
        let right_x = mx + mw - 22.0;
        let mut cur_y = my + 56.0;

        // Group 1: Aktiválás
        d2d.draw_text_simple(lang.help_group_activation(), left_x, cur_y, right_x, cur_y + 18.0, 12.5, (0.22, 0.74, 0.97, 1.0), true, false);
        cur_y += 20.0;
        let act_line = format!(
            "• {} ({})",
            self.temp_settings.global_hotkey,
            if lang == crate::i18n::Language::Hu { "bárhonnan a rendszerből" } else { "from anywhere in Windows" }
        );
        d2d.draw_text_simple(&act_line, left_x + 8.0, cur_y, right_x, cur_y + 18.0, 12.0, (0.85, 0.88, 0.92, 1.0), false, false);
        cur_y += 26.0;

        // Group 2: Rajzeszközök
        d2d.draw_text_simple(lang.help_group_tools(), left_x, cur_y, right_x, cur_y + 18.0, 12.5, (0.22, 0.74, 0.97, 1.0), true, false);
        cur_y += 20.0;
        for line in lang.help_tool_lines() {
            d2d.draw_text_simple(line, left_x + 8.0, cur_y, right_x, cur_y + 17.0, 11.5, (0.85, 0.88, 0.92, 1.0), false, false);
            cur_y += 19.0;
        }
        cur_y += 8.0;

        // Group 3: Színek és Gyorsbillentyűk
        d2d.draw_text_simple(lang.help_group_shortcuts(), left_x, cur_y, right_x, cur_y + 18.0, 12.5, (0.22, 0.74, 0.97, 1.0), true, false);
        cur_y += 20.0;
        for line in lang.help_shortcut_lines() {
            d2d.draw_text_simple(line, left_x + 8.0, cur_y, right_x, cur_y + 17.0, 11.5, (0.85, 0.88, 0.92, 1.0), false, false);
            cur_y += 19.0;
        }

        // Action button
        let is_act_hov = self.hovered_modal_btn == Some(ModalButton::Action);
        let act_bg = if is_act_hov { (0.04, 0.52, 1.0, 1.0) } else { (0.04, 0.52, 1.0, 0.88) };
        d2d.fill_rounded_rectangle(act.0, act.1, act.2, act.3, 8.0, act_bg);
        d2d.draw_rounded_rectangle(act.0, act.1, act.2, act.3, 8.0, (1.0, 1.0, 1.0, 0.3), 1.0);
        d2d.draw_text_simple(lang.help_btn_ok(), act.0, act.1, act.2, act.3, 13.0, (1.0, 1.0, 1.0, 1.0), true, true);
    }
}

pub struct SettingsControls {
    pub tab_rects: [(usize, (f32, f32, f32, f32)); 2],
    pub lang_rects: Vec<(crate::i18n::Language, (f32, f32, f32, f32))>,
    pub hk_rects: Vec<(String, (f32, f32, f32, f32))>,
    pub auto_r: (f32, f32, f32, f32),
    pub upd_r: (f32, f32, f32, f32),
    pub tool_key_rects: Vec<(ToolMode, (f32, f32, f32, f32))>,
    pub reset_kb_r: (f32, f32, f32, f32),
}

impl OverlayState {
    pub fn get_settings_controls(&self) -> Option<SettingsControls> {
        let (card, _, _) = self.get_modal_layout()?;
        let (mx, my, mx2, _) = card;
        let mw = mx2 - mx;
        let left_x = mx + 22.0;
        let right_x = mx + mw - 22.0;
        let start_btn_x = left_x + 8.0;

        // Tabs
        let tab_y1 = my + 54.0;
        let tab_y2 = my + 86.0;
        let tab_w = 140.0;
        let tab_gap = 10.0;
        let tab0_r = (start_btn_x, tab_y1, start_btn_x + tab_w, tab_y2);
        let tab1_r = (start_btn_x + tab_w + tab_gap, tab_y1, start_btn_x + tab_w * 2.0 + tab_gap, tab_y2);
        let tab_rects = [(0, tab0_r), (1, tab1_r)];

        // Tab 0: General
        let lang_y = my + 134.0;
        let lang_w = 130.0;
        let lang_gap = 12.0;
        let hu_r = (start_btn_x, lang_y, start_btn_x + lang_w, lang_y + 32.0);
        let en_r = (start_btn_x + lang_w + lang_gap, lang_y, start_btn_x + lang_w + lang_gap + lang_w, lang_y + 32.0);
        let lang_rects = vec![
            (crate::i18n::Language::Hu, hu_r),
            (crate::i18n::Language::En, en_r),
        ];

        let hk_y = my + 224.0;
        let btn_w = 134.0;
        let btn_gap = 12.0;
        let hotkey_options = ["Ctrl+2", "F8", "Ctrl+Alt+D", "Win+Alt+D"];
        let mut hk_rects = Vec::new();
        for (idx, opt) in hotkey_options.iter().enumerate() {
            let bx1 = start_btn_x + (idx as f32) * (btn_w + btn_gap);
            let by1 = hk_y;
            let bx2 = bx1 + btn_w;
            let by2 = by1 + 32.0;
            hk_rects.push((opt.to_string(), (bx1, by1, bx2, by2)));
        }

        let auto_y = my + 316.0;
        let auto_r = (left_x + 8.0, auto_y, right_x, auto_y + 24.0);

        let upd_y = my + 350.0;
        let upd_r = (left_x + 8.0, upd_y, right_x, upd_y + 24.0);

        // Tab 1: Keybindings Grid
        let col1_x = start_btn_x;
        let col_w = 280.0;
        let col2_x = start_btn_x + col_w + 16.0;
        let grid_y = my + 166.0;
        let row_h = 36.0;

        let col1_tools = [
            ToolMode::Freehand,
            ToolMode::Line,
            ToolMode::Arrow,
            ToolMode::Rectangle,
            ToolMode::FilledRectangle,
            ToolMode::Circle,
        ];
        let col2_tools = [
            ToolMode::NumberedBadge,
            ToolMode::Curve,
            ToolMode::Text,
            ToolMode::Blur,
            ToolMode::Snip,
            ToolMode::Pipette,
        ];

        let mut tool_key_rects = Vec::new();
        for (i, &t) in col1_tools.iter().enumerate() {
            let ry1 = grid_y + (i as f32) * row_h;
            let ry2 = ry1 + 30.0;
            tool_key_rects.push((t, (col1_x, ry1, col1_x + col_w, ry2)));
        }
        for (i, &t) in col2_tools.iter().enumerate() {
            let ry1 = grid_y + (i as f32) * row_h;
            let ry2 = ry1 + 30.0;
            tool_key_rects.push((t, (col2_x, ry1, col2_x + col_w, ry2)));
        }

        let reset_y = my + 472.0;
        let reset_w = 260.0;
        let reset_kb_r = (start_btn_x, reset_y, start_btn_x + reset_w, reset_y + 32.0);

        Some(SettingsControls {
            tab_rects,
            lang_rects,
            hk_rects,
            auto_r,
            upd_r,
            tool_key_rects,
            reset_kb_r,
        })
    }

    fn render_settings_modal(&self, d2d: &D2DContext) {
        let (card, close, act) = match self.get_modal_layout() {
            Some(l) => l,
            None => return,
        };

        let (mx, my, mx2, my2) = card;
        let mw = mx2 - mx;
        let lang = self.temp_settings.language;

        // 1. Semi-transparent dark overlay dimming
        d2d.fill_rectangle(0.0, 0.0, self.capture.width as f32, self.capture.height as f32, (0.0, 0.0, 0.0, 0.55));

        // 2. Drop shadows
        d2d.fill_rounded_rectangle(mx - 4.0, my + 4.0, mx2 + 4.0, my2 + 12.0, 16.0, (0.0, 0.0, 0.0, 0.45));
        d2d.fill_rounded_rectangle(mx - 2.0, my + 2.0, mx2 + 2.0, my2 + 6.0, 16.0, (0.0, 0.0, 0.0, 0.30));

        // 3. Card body
        d2d.fill_rounded_rectangle(mx, my, mx2, my2, 16.0, (0.10, 0.12, 0.16, 0.97));
        d2d.draw_rounded_rectangle(mx, my, mx2, my2, 16.0, (1.0, 1.0, 1.0, 0.16), 1.2);

        // 4. Header title & close button
        d2d.draw_gear_icon(mx + 30.0, my + 25.0, (0.22, 0.74, 0.97, 1.0), 1.6);
        d2d.draw_text_simple(lang.settings_title(), mx + 44.0, my + 12.0, mx + mw - 50.0, my + 38.0, 15.0, (1.0, 1.0, 1.0, 1.0), true, false);

        let is_close_hov = self.hovered_modal_btn == Some(ModalButton::Close);
        let close_cx = (close.0 + close.2) / 2.0;
        let close_cy = (close.1 + close.3) / 2.0;
        if is_close_hov {
            d2d.fill_rounded_rectangle(close.0, close.1, close.2, close.3, 7.0, (1.0, 0.23, 0.19, 0.85));
            d2d.draw_close_icon(close_cx, close_cy, 4.5, (1.0, 1.0, 1.0, 1.0), 1.8);
        } else {
            d2d.draw_close_icon(close_cx, close_cy, 4.5, (0.75, 0.77, 0.80, 1.0), 1.6);
        }

        // Header separator
        d2d.draw_line(mx + 16.0, my + 46.0, mx + mw - 16.0, my + 46.0, (1.0, 1.0, 1.0, 0.12), 1.0);

        let left_x = mx + 22.0;
        let right_x = mx + mw - 22.0;
        let start_btn_x = left_x + 8.0;

        // TAB BAR
        let tab_w = 140.0;
        let tab_h = 32.0;
        let tab_gap = 10.0;
        let tab0_x = start_btn_x;
        let tab1_x = start_btn_x + tab_w + tab_gap;
        let tab_y = my + 54.0;

        let tab0_active = self.settings_tab == 0;
        let tab0_bg = if tab0_active { (0.04, 0.52, 1.0, 0.95) } else { (1.0, 1.0, 1.0, 0.08) };
        let tab0_border = if tab0_active { (1.0, 1.0, 1.0, 0.40) } else { (1.0, 1.0, 1.0, 0.15) };
        d2d.fill_rounded_rectangle(tab0_x, tab_y, tab0_x + tab_w, tab_y + tab_h, 7.0, tab0_bg);
        d2d.draw_rounded_rectangle(tab0_x, tab_y, tab0_x + tab_w, tab_y + tab_h, 7.0, tab0_border, 1.0);
        let tab0_icon_col = if tab0_active { (1.0, 1.0, 1.0, 1.0) } else { (0.75, 0.78, 0.85, 1.0) };
        d2d.draw_gear_icon(tab0_x + 18.0, tab_y + tab_h / 2.0, tab0_icon_col, 1.3);
        d2d.draw_text_simple(lang.settings_tab_general(), tab0_x + 30.0, tab_y, tab0_x + tab_w - 6.0, tab_y + tab_h, 12.0, (1.0, 1.0, 1.0, 1.0), true, true);

        let tab1_active = self.settings_tab == 1;
        let tab1_bg = if tab1_active { (0.04, 0.52, 1.0, 0.95) } else { (1.0, 1.0, 1.0, 0.08) };
        let tab1_border = if tab1_active { (1.0, 1.0, 1.0, 0.40) } else { (1.0, 1.0, 1.0, 0.15) };
        d2d.fill_rounded_rectangle(tab1_x, tab_y, tab1_x + tab_w, tab_y + tab_h, 7.0, tab1_bg);
        d2d.draw_rounded_rectangle(tab1_x, tab_y, tab1_x + tab_w, tab_y + tab_h, 7.0, tab1_border, 1.0);
        let tab1_icon_col = if tab1_active { (1.0, 1.0, 1.0, 1.0) } else { (0.75, 0.78, 0.85, 1.0) };
        d2d.draw_keyboard_icon(tab1_x + 20.0, tab_y + tab_h / 2.0, tab1_icon_col, 1.3);
        d2d.draw_text_simple(lang.settings_tab_keybindings(), tab1_x + 32.0, tab_y, tab1_x + tab_w - 6.0, tab_y + tab_h, 12.0, (1.0, 1.0, 1.0, 1.0), true, true);

        // Separator line below tab bar
        d2d.draw_line(mx + 16.0, my + 96.0, mx + mw - 16.0, my + 96.0, (1.0, 1.0, 1.0, 0.10), 1.0);

        if self.settings_tab == 0 {
            // ==================== TAB 0: GENERAL ====================
            let mut cur_y = my + 110.0;

            // SECTION 1: Nyelv / Language
            d2d.draw_text_simple(lang.settings_section_lang(), left_x, cur_y, right_x, cur_y + 18.0, 12.5, (0.22, 0.74, 0.97, 1.0), true, false);
            cur_y += 24.0;

            let lang_opts = [
                (crate::i18n::Language::Hu, "Magyar"),
                (crate::i18n::Language::En, "English"),
            ];
            let lang_btn_w = 130.0;
            let lang_gap = 12.0;

            for (idx, (l_code, l_label)) in lang_opts.iter().enumerate() {
                let bx1 = start_btn_x + (idx as f32) * (lang_btn_w + lang_gap);
                let by1 = cur_y;
                let bx2 = bx1 + lang_btn_w;
                let by2 = by1 + 32.0;

                let is_selected = self.temp_settings.language == *l_code;
                if is_selected {
                    d2d.fill_rounded_rectangle(bx1, by1, bx2, by2, 8.0, (0.04, 0.52, 1.0, 0.95));
                    d2d.draw_rounded_rectangle(bx1, by1, bx2, by2, 8.0, (1.0, 1.0, 1.0, 0.4), 1.2);
                    d2d.draw_checkmark_icon(bx1 + 18.0, (by1 + by2) / 2.0, 7.0, (1.0, 1.0, 1.0, 1.0), 1.8);
                    d2d.draw_text_simple(l_label, bx1 + 28.0, by1, bx2, by2, 12.0, (1.0, 1.0, 1.0, 1.0), true, true);
                } else {
                    d2d.fill_rounded_rectangle(bx1, by1, bx2, by2, 8.0, (1.0, 1.0, 1.0, 0.07));
                    d2d.draw_rounded_rectangle(bx1, by1, bx2, by2, 8.0, (1.0, 1.0, 1.0, 0.15), 1.0);
                    d2d.draw_text_simple(l_label, bx1, by1, bx2, by2, 12.0, (0.85, 0.88, 0.92, 1.0), false, true);
                }
            }
            cur_y += 52.0;

            // Separator line 1
            d2d.draw_line(mx + 20.0, cur_y, mx + mw - 20.0, cur_y, (1.0, 1.0, 1.0, 0.08), 1.0);
            cur_y += 14.0;

            // SECTION 2: Globális indítóbillentyű
            d2d.draw_text_simple(lang.settings_section_hotkey(), left_x, cur_y, right_x, cur_y + 18.0, 12.5, (0.22, 0.74, 0.97, 1.0), true, false);
            cur_y += 24.0;

            let hotkey_options = ["Ctrl+2", "F8", "Ctrl+Alt+D", "Win+Alt+D"];
            let btn_w = 134.0;
            let btn_gap = 12.0;

            for (idx, opt) in hotkey_options.iter().enumerate() {
                let bx1 = start_btn_x + (idx as f32) * (btn_w + btn_gap);
                let by1 = cur_y;
                let bx2 = bx1 + btn_w;
                let by2 = by1 + 32.0;

                let is_selected = self.temp_settings.global_hotkey == *opt;
                if is_selected {
                    d2d.fill_rounded_rectangle(bx1, by1, bx2, by2, 8.0, (0.04, 0.52, 1.0, 0.95));
                    d2d.draw_rounded_rectangle(bx1, by1, bx2, by2, 8.0, (1.0, 1.0, 1.0, 0.4), 1.2);
                    d2d.draw_checkmark_icon(bx1 + 16.0, (by1 + by2) / 2.0, 7.0, (1.0, 1.0, 1.0, 1.0), 1.8);
                    d2d.draw_text_simple(opt, bx1 + 24.0, by1, bx2, by2, 12.0, (1.0, 1.0, 1.0, 1.0), true, true);
                } else {
                    d2d.fill_rounded_rectangle(bx1, by1, bx2, by2, 8.0, (1.0, 1.0, 1.0, 0.07));
                    d2d.draw_rounded_rectangle(bx1, by1, bx2, by2, 8.0, (1.0, 1.0, 1.0, 0.15), 1.0);
                    d2d.draw_text_simple(opt, bx1, by1, bx2, by2, 12.0, (0.85, 0.88, 0.92, 1.0), false, true);
                }
            }
            cur_y += 52.0;

            // Separator line 2
            d2d.draw_line(mx + 20.0, cur_y, mx + mw - 20.0, cur_y, (1.0, 1.0, 1.0, 0.08), 1.0);
            cur_y += 14.0;

            // SECTION 3: Rendszer beállítások
            d2d.draw_text_simple(lang.settings_section_system(), left_x, cur_y, right_x, cur_y + 18.0, 12.5, (0.22, 0.74, 0.97, 1.0), true, false);
            cur_y += 24.0;

            // Toggle 1: Autostart
            let check_box_size = 18.0;
            let cb_y = cur_y + 2.0;
            if self.temp_settings.autostart {
                d2d.fill_rounded_rectangle(left_x + 8.0, cb_y, left_x + 8.0 + check_box_size, cb_y + check_box_size, 4.0, (0.04, 0.52, 1.0, 0.95));
                d2d.draw_checkmark_icon(left_x + 8.0 + check_box_size / 2.0, cb_y + check_box_size / 2.0, 8.0, (1.0, 1.0, 1.0, 1.0), 1.8);
            } else {
                d2d.fill_rounded_rectangle(left_x + 8.0, cb_y, left_x + 8.0 + check_box_size, cb_y + check_box_size, 4.0, (1.0, 1.0, 1.0, 0.08));
                d2d.draw_rounded_rectangle(left_x + 8.0, cb_y, left_x + 8.0 + check_box_size, cb_y + check_box_size, 4.0, (1.0, 1.0, 1.0, 0.25), 1.0);
            }
            d2d.draw_text_simple(lang.settings_autostart(), left_x + 36.0, cur_y + 2.0, right_x, cur_y + 24.0, 12.0, (0.88, 0.90, 0.94, 1.0), false, false);
            cur_y += 34.0;

            // Toggle 2: Auto check update / Store update button
            let cb_y2 = cur_y + 2.0;
            #[cfg(feature = "store")]
            {
                d2d.fill_rounded_rectangle(left_x + 8.0, cb_y2 - 2.0, right_x - 8.0, cb_y2 + check_box_size + 4.0, 6.0, (0.04, 0.52, 1.0, 0.15));
                d2d.draw_rounded_rectangle(left_x + 8.0, cb_y2 - 2.0, right_x - 8.0, cb_y2 + check_box_size + 4.0, 6.0, (0.04, 0.52, 1.0, 0.40), 1.0);
                d2d.draw_refresh_icon(left_x + 22.0, cb_y2 + check_box_size / 2.0 + 1.0, (0.22, 0.74, 0.97, 1.0), 1.3);
                d2d.draw_text_simple(lang.settings_check_updates(), left_x + 36.0, cur_y + 2.0, right_x - 12.0, cur_y + 24.0, 12.0, (0.88, 0.90, 0.94, 1.0), false, false);
            }
            #[cfg(not(feature = "store"))]
            {
                if self.temp_settings.check_updates {
                    d2d.fill_rounded_rectangle(left_x + 8.0, cb_y2, left_x + 8.0 + check_box_size, cb_y2 + check_box_size, 4.0, (0.04, 0.52, 1.0, 0.95));
                    d2d.draw_checkmark_icon(left_x + 8.0 + check_box_size / 2.0, cb_y2 + check_box_size / 2.0, 8.0, (1.0, 1.0, 1.0, 1.0), 1.8);
                } else {
                    d2d.fill_rounded_rectangle(left_x + 8.0, cb_y2, left_x + 8.0 + check_box_size, cb_y2 + check_box_size, 4.0, (1.0, 1.0, 1.0, 0.08));
                    d2d.draw_rounded_rectangle(left_x + 8.0, cb_y2, left_x + 8.0 + check_box_size, cb_y2 + check_box_size, 4.0, (1.0, 1.0, 1.0, 0.25), 1.0);
                }
                d2d.draw_text_simple(lang.settings_check_updates(), left_x + 36.0, cur_y + 2.0, right_x, cur_y + 24.0, 12.0, (0.88, 0.90, 0.94, 1.0), false, false);
            }
            cur_y += 38.0;

            // Separator line 3
            d2d.draw_line(mx + 20.0, cur_y, mx + mw - 20.0, cur_y, (1.0, 1.0, 1.0, 0.08), 1.0);
            cur_y += 14.0;

            // SECTION 4: OCR Status Card
            d2d.draw_text_simple(lang.settings_section_ocr(), left_x, cur_y, right_x, cur_y + 18.0, 12.5, (0.22, 0.74, 0.97, 1.0), true, false);
            cur_y += 24.0;

            let ocr_status = crate::ocr::get_ocr_status();
            let card_x1 = start_btn_x;
            let card_x2 = right_x - 8.0;
            let card_y1 = cur_y;
            let card_y2 = card_y1 + 54.0;

            if ocr_status.is_supported {
                // Active green-tinted card
                d2d.fill_rounded_rectangle(card_x1, card_y1, card_x2, card_y2, 8.0, (0.10, 0.45, 0.25, 0.25));
                d2d.draw_rounded_rectangle(card_x1, card_y1, card_x2, card_y2, 8.0, (0.25, 0.85, 0.45, 0.60), 1.0);
                d2d.draw_copy_text_icon(card_x1 + 20.0, (card_y1 + card_y2) / 2.0, (0.40, 1.0, 0.60, 1.0), 1.5);

                let title = lang.settings_ocr_active(&ocr_status.language_tag);
                d2d.draw_text_simple(&title, card_x1 + 38.0, card_y1 + 8.0, card_x2 - 12.0, card_y1 + 26.0, 12.0, (0.40, 1.0, 0.60, 1.0), true, false);
                d2d.draw_text_simple(lang.settings_ocr_active_desc(), card_x1 + 38.0, card_y1 + 28.0, card_x2 - 12.0, card_y2 - 6.0, 11.0, (0.80, 0.84, 0.90, 1.0), false, false);
            } else {
                // Inactive amber/gray card
                d2d.fill_rounded_rectangle(card_x1, card_y1, card_x2, card_y2, 8.0, (0.45, 0.25, 0.10, 0.25));
                d2d.draw_rounded_rectangle(card_x1, card_y1, card_x2, card_y2, 8.0, (0.85, 0.50, 0.20, 0.60), 1.0);
                d2d.draw_copy_text_icon(card_x1 + 20.0, (card_y1 + card_y2) / 2.0, (1.0, 0.65, 0.35, 1.0), 1.5);

                d2d.draw_text_simple(lang.settings_ocr_inactive(), card_x1 + 38.0, card_y1 + 8.0, card_x2 - 12.0, card_y1 + 26.0, 12.0, (1.0, 0.65, 0.35, 1.0), true, false);
                d2d.draw_text_simple(lang.settings_ocr_inactive_desc(), card_x1 + 38.0, card_y1 + 28.0, card_x2 - 12.0, card_y2 - 6.0, 11.0, (0.80, 0.84, 0.90, 1.0), false, false);
            }
            cur_y += 66.0;

            d2d.draw_text_simple(lang.settings_portable_note(), left_x + 8.0, cur_y, right_x, cur_y + 16.0, 11.0, (0.60, 0.64, 0.72, 1.0), false, false);
        } else {
            // ==================== TAB 1: KEYBINDINGS ====================
            let cur_y = my + 108.0;
            d2d.draw_text_simple(lang.settings_kb_title(), left_x, cur_y, right_x, cur_y + 18.0, 12.5, (0.22, 0.74, 0.97, 1.0), true, false);

            let banner_y = cur_y + 22.0;
            if let Some(tool) = self.rebinding_tool {
                let msg = lang.settings_kb_rebinding_hint(tool.label(lang));
                d2d.fill_rounded_rectangle(left_x + 8.0, banner_y, right_x, banner_y + 26.0, 6.0, (1.0, 0.55, 0.0, 0.25));
                d2d.draw_rounded_rectangle(left_x + 8.0, banner_y, right_x, banner_y + 26.0, 6.0, (1.0, 0.65, 0.0, 0.8), 1.2);
                d2d.draw_text_simple(&msg, left_x + 16.0, banner_y, right_x - 16.0, banner_y + 26.0, 11.5, (1.0, 0.85, 0.4, 1.0), true, false);
            } else {
                d2d.draw_text_simple(lang.settings_kb_desc(), left_x + 8.0, banner_y + 4.0, right_x, banner_y + 24.0, 11.0, (0.70, 0.75, 0.82, 1.0), false, false);
            }

            let col1_x = start_btn_x;
            let col_w = 280.0;
            let col2_x = start_btn_x + col_w + 16.0;
            let grid_y = my + 166.0;
            let row_h = 36.0;

            let col1_tools = [
                ToolMode::Freehand,
                ToolMode::Line,
                ToolMode::Arrow,
                ToolMode::Rectangle,
                ToolMode::FilledRectangle,
                ToolMode::Circle,
            ];
            let col2_tools = [
                ToolMode::NumberedBadge,
                ToolMode::Curve,
                ToolMode::Text,
                ToolMode::Blur,
                ToolMode::Snip,
                ToolMode::Pipette,
            ];

            let draw_tool_card = |d2d: &D2DContext, t: ToolMode, x1: f32, y1: f32, w: f32, is_rebind: bool| {
                let x2 = x1 + w;
                let y2 = y1 + 30.0;

                // Card background
                d2d.fill_rounded_rectangle(x1, y1, x2, y2, 6.0, (1.0, 1.0, 1.0, 0.05));
                d2d.draw_rounded_rectangle(x1, y1, x2, y2, 6.0, (1.0, 1.0, 1.0, 0.10), 1.0);

                // Vector Icon
                let icon_cx = x1 + 18.0;
                let icon_cy = (y1 + y2) / 2.0;
                let icon_col = if is_rebind { (1.0, 0.65, 0.0, 1.0) } else { (0.22, 0.74, 0.97, 1.0) };
                t.draw_icon(d2d, icon_cx, icon_cy, icon_col, 1.4);

                // Label
                let label = t.label(lang);
                d2d.draw_text_simple(label, x1 + 36.0, y1, x2 - 52.0, y2, 12.0, (0.90, 0.92, 0.96, 1.0), false, false);

                // Key button pill
                let pill_x1 = x2 - 46.0;
                let pill_x2 = x2 - 6.0;
                let pill_y1 = y1 + 3.0;
                let pill_y2 = y2 - 3.0;

                if is_rebind {
                    d2d.fill_rounded_rectangle(pill_x1, pill_y1, pill_x2, pill_y2, 5.0, (1.0, 0.55, 0.0, 0.95));
                    d2d.draw_rounded_rectangle(pill_x1, pill_y1, pill_x2, pill_y2, 5.0, (1.0, 1.0, 1.0, 0.8), 1.2);
                    d2d.draw_text_simple("?", pill_x1, pill_y1, pill_x2, pill_y2, 12.5, (1.0, 1.0, 1.0, 1.0), true, true);
                } else {
                    d2d.fill_rounded_rectangle(pill_x1, pill_y1, pill_x2, pill_y2, 5.0, (1.0, 1.0, 1.0, 0.14));
                    d2d.draw_rounded_rectangle(pill_x1, pill_y1, pill_x2, pill_y2, 5.0, (1.0, 1.0, 1.0, 0.28), 1.0);
                    let key_str = self.temp_settings.keybindings.get_key(t).to_string();
                    d2d.draw_text_simple(&key_str, pill_x1, pill_y1, pill_x2, pill_y2, 12.0, (1.0, 1.0, 1.0, 1.0), true, true);
                }
            };

            for (i, &t) in col1_tools.iter().enumerate() {
                let ry1 = grid_y + (i as f32) * row_h;
                draw_tool_card(d2d, t, col1_x, ry1, col_w, self.rebinding_tool == Some(t));
            }
            for (i, &t) in col2_tools.iter().enumerate() {
                let ry1 = grid_y + (i as f32) * row_h;
                draw_tool_card(d2d, t, col2_x, ry1, col_w, self.rebinding_tool == Some(t));
            }

            // Separator line below grid
            d2d.draw_line(mx + 20.0, my + 392.0, mx + mw - 20.0, my + 392.0, (1.0, 1.0, 1.0, 0.08), 1.0);

            // Spring notes
            d2d.draw_text_simple(lang.settings_kb_spring_note(), left_x + 8.0, my + 402.0, right_x, my + 418.0, 11.0, (0.75, 0.80, 0.88, 1.0), false, false);
            d2d.draw_text_simple(lang.settings_tip_1(), left_x + 8.0, my + 422.0, right_x, my + 438.0, 11.0, (0.65, 0.70, 0.78, 1.0), false, false);
            d2d.draw_text_simple(lang.settings_tip_2(), left_x + 8.0, my + 438.0, right_x, my + 454.0, 11.0, (0.65, 0.70, 0.78, 1.0), false, false);

            // Reset button
            let reset_y = my + 472.0;
            let reset_w = 260.0;
            d2d.fill_rounded_rectangle(start_btn_x, reset_y, start_btn_x + reset_w, reset_y + 32.0, 6.0, (1.0, 1.0, 1.0, 0.08));
            d2d.draw_rounded_rectangle(start_btn_x, reset_y, start_btn_x + reset_w, reset_y + 32.0, 6.0, (1.0, 1.0, 1.0, 0.18), 1.0);
            d2d.draw_refresh_icon(start_btn_x + 18.0, reset_y + 16.0, (0.85, 0.88, 0.94, 1.0), 1.4);
            d2d.draw_text_simple(lang.settings_kb_reset_btn(), start_btn_x + 28.0, reset_y, start_btn_x + reset_w, reset_y + 32.0, 11.5, (0.85, 0.88, 0.94, 1.0), true, true);
        }

        // Action button "Mentés és Bezárás" / "Save & Close"
        let is_act_hov = self.hovered_modal_btn == Some(ModalButton::Action);
        let act_bg = if is_act_hov { (0.04, 0.52, 1.0, 1.0) } else { (0.04, 0.52, 1.0, 0.90) };
        d2d.fill_rounded_rectangle(act.0, act.1, act.2, act.3, 8.0, act_bg);
        d2d.draw_rounded_rectangle(act.0, act.1, act.2, act.3, 8.0, (1.0, 1.0, 1.0, 0.35), 1.0);
        d2d.draw_text_simple(lang.settings_btn_save(), act.0, act.1, act.2, act.3, 13.0, (1.0, 1.0, 1.0, 1.0), true, true);
    }

    fn render_about_modal(&self, d2d: &D2DContext) {
        let (card, close, act) = match self.get_modal_layout() {
            Some(l) => l,
            None => return,
        };

        let (mx, my, mx2, my2) = card;
        let mw = mx2 - mx;
        let lang = self.temp_settings.language;

        // 1. Semi-transparent dark overlay dimming
        d2d.fill_rectangle(0.0, 0.0, self.capture.width as f32, self.capture.height as f32, (0.0, 0.0, 0.0, 0.55));

        // 2. Drop shadows
        d2d.fill_rounded_rectangle(mx - 4.0, my + 4.0, mx2 + 4.0, my2 + 12.0, 16.0, (0.0, 0.0, 0.0, 0.45));
        d2d.fill_rounded_rectangle(mx - 2.0, my + 2.0, mx2 + 2.0, my2 + 6.0, 16.0, (0.0, 0.0, 0.0, 0.30));

        // 3. Card body
        d2d.fill_rounded_rectangle(mx, my, mx2, my2, 16.0, (0.10, 0.12, 0.16, 0.97));
        d2d.draw_rounded_rectangle(mx, my, mx2, my2, 16.0, (1.0, 1.0, 1.0, 0.16), 1.2);

        // 4. Header title & close button
        d2d.draw_info_icon(mx + 30.0, my + 25.0, (0.22, 0.74, 0.97, 1.0), 1.6);
        d2d.draw_text_simple(lang.about_title(), mx + 44.0, my + 12.0, mx + mw - 50.0, my + 38.0, 15.0, (1.0, 1.0, 1.0, 1.0), true, false);

        let is_close_hov = self.hovered_modal_btn == Some(ModalButton::Close);
        let close_cx = (close.0 + close.2) / 2.0;
        let close_cy = (close.1 + close.3) / 2.0;
        if is_close_hov {
            d2d.fill_rounded_rectangle(close.0, close.1, close.2, close.3, 7.0, (1.0, 0.23, 0.19, 0.85));
            d2d.draw_close_icon(close_cx, close_cy, 4.5, (1.0, 1.0, 1.0, 1.0), 1.8);
        } else {
            d2d.draw_close_icon(close_cx, close_cy, 4.5, (0.75, 0.77, 0.80, 1.0), 1.6);
        }

        // Header separator
        d2d.draw_line(mx + 16.0, my + 46.0, mx + mw - 16.0, my + 46.0, (1.0, 1.0, 1.0, 0.12), 1.0);

        // Logo & Title (Vector SVG direct render)
        d2d.draw_svg_logo(mx + 22.0, my + 58.0, mx + 68.0, my + 104.0);
        d2d.draw_text_simple(concat!("DrawIt v", env!("CARGO_PKG_VERSION")), mx + 78.0, my + 62.0, mx + mw - 20.0, my + 84.0, 15.0, (1.0, 1.0, 1.0, 1.0), true, false);
        d2d.draw_text_simple(lang.about_subtitle(), mx + 78.0, my + 85.0, mx + mw - 20.0, my + 104.0, 11.5, (0.75, 0.78, 0.84, 1.0), false, false);

        // Divider
        d2d.draw_line(mx + 20.0, my + 116.0, mx + mw - 20.0, my + 116.0, (1.0, 1.0, 1.0, 0.08), 1.0);

        // Feature bullet points
        let mut cur_y = my + 126.0;
        for b in lang.about_bullets() {
            d2d.draw_text_simple(b, mx + 24.0, cur_y, mx + mw - 24.0, cur_y + 18.0, 11.5, (0.85, 0.88, 0.92, 1.0), false, false);
            cur_y += 21.0;
        }

        // Website Link Pill Button
        let bw = 270.0;
        let bx1 = mx + (mw - bw) / 2.0;
        let by1 = my + 222.0;
        let bx2 = bx1 + bw;
        let by2 = by1 + 30.0;
        d2d.fill_rounded_rectangle(bx1, by1, bx2, by2, 7.0, (1.0, 1.0, 1.0, 0.06));
        d2d.draw_rounded_rectangle(bx1, by1, bx2, by2, 7.0, (1.0, 1.0, 1.0, 0.14), 1.0);
        d2d.draw_globe_icon(bx1 + 18.0, (by1 + by2) / 2.0, (0.78, 0.82, 0.90, 1.0), 1.3);
        d2d.draw_text_simple("https://drawit.csuszy.dev/", bx1 + 30.0, by1, bx2 - 24.0, by2, 12.0, (0.78, 0.82, 0.90, 1.0), true, false);
        d2d.draw_external_link_icon(bx2 - 16.0, (by1 + by2) / 2.0, (0.78, 0.82, 0.90, 1.0), 1.3);

        // Action button "Bezárás" / "Close"
        let is_act_hov = self.hovered_modal_btn == Some(ModalButton::Action);
        let act_bg = if is_act_hov { (0.04, 0.52, 1.0, 1.0) } else { (0.04, 0.52, 1.0, 0.88) };
        d2d.fill_rounded_rectangle(act.0, act.1, act.2, act.3, 8.0, act_bg);
        d2d.draw_rounded_rectangle(act.0, act.1, act.2, act.3, 8.0, (1.0, 1.0, 1.0, 0.3), 1.0);
        d2d.draw_text_simple(lang.about_btn_close(), act.0, act.1, act.2, act.3, 13.0, (1.0, 1.0, 1.0, 1.0), true, true);
    }

    fn render_badge(&self, d2d: &D2DContext, cx: f32, cy: f32, number: usize, color: (f32, f32, f32, f32), thickness: f32) {
        let radius = (thickness * 0.75 + 7.5).clamp(9.0, 18.0);
        // Shadow
        d2d.fill_ellipse(cx, cy + 1.0, radius + 0.5, radius + 0.5, (0.0, 0.0, 0.0, 0.25));
        // Badge body
        d2d.fill_ellipse(cx, cy, radius, radius, (color.0, color.1, color.2, 1.0));
        // Outer ring
        let border_w = (thickness * 0.15 + 1.0).clamp(1.2, 2.0);
        d2d.draw_ellipse(cx, cy, radius, radius, (1.0, 1.0, 1.0, 0.95), border_w);
        // Number text
        let num_str = format!("{}", number);
        let font_sz = if number >= 10 {
            radius * 0.92
        } else {
            radius * 1.08
        };
        d2d.draw_text_simple(&num_str, cx - radius, cy - radius, cx + radius, cy + radius, font_sz, (1.0, 1.0, 1.0, 1.0), true, true);
    }

    fn render_action(&self, d2d: &D2DContext, action: &DrawAction) {
        match action {
            DrawAction::Freehand { points, color, thickness, opacity } => {
                let col = ((color.0 as f32)/255.0, (color.1 as f32)/255.0, (color.2 as f32)/255.0, *opacity);
                d2d.draw_polyline(points, col, *thickness);
            }
            DrawAction::Line { start, end, color, thickness, opacity } => {
                let col = ((color.0 as f32)/255.0, (color.1 as f32)/255.0, (color.2 as f32)/255.0, *opacity);
                d2d.draw_line(start.0, start.1, end.0, end.1, col, *thickness);
            }
            DrawAction::Rectangle { start, end, color, thickness, opacity, fill } => {
                let col = ((color.0 as f32)/255.0, (color.1 as f32)/255.0, (color.2 as f32)/255.0, *opacity);
                let l = start.0.min(end.0);
                let t = start.1.min(end.1);
                let r = start.0.max(end.0);
                let b = start.1.max(end.1);
                if *fill {
                    d2d.fill_rectangle(l, t, r, b, col);
                } else {
                    d2d.draw_rectangle(l, t, r, b, col, *thickness);
                }
            }
            DrawAction::Circle { start, end, color, thickness, opacity } => {
                let col = ((color.0 as f32)/255.0, (color.1 as f32)/255.0, (color.2 as f32)/255.0, *opacity);
                let cx = (start.0 + end.0) / 2.0;
                let cy = (start.1 + end.1) / 2.0;
                let rx = (end.0 - start.0).abs() / 2.0;
                let ry = (end.1 - start.1).abs() / 2.0;
                d2d.draw_ellipse(cx, cy, rx, ry, col, *thickness);
            }
            DrawAction::Arrow { start, end, color, thickness, opacity } => {
                let col = ((color.0 as f32)/255.0, (color.1 as f32)/255.0, (color.2 as f32)/255.0, *opacity);
                d2d.draw_arrow(start.0, start.1, end.0, end.1, col, *thickness);
            }
            DrawAction::NumberedArrow { start, end, number, color, thickness, opacity } => {
                let col = ((color.0 as f32)/255.0, (color.1 as f32)/255.0, (color.2 as f32)/255.0, *opacity);
                let dx = end.0 - start.0;
                let dy = end.1 - start.1;
                let dist = (dx * dx + dy * dy).sqrt();

                let radius = (*thickness * 0.75 + 7.5).clamp(9.0, 18.0);
                if dist > radius + 4.0 {
                    d2d.draw_arrow(start.0, start.1, end.0, end.1, col, *thickness);
                }
                self.render_badge(d2d, start.0, start.1, *number, col, *thickness);
            }
            DrawAction::Curve { start, ctrl, end, color, thickness, opacity } => {
                let col = ((color.0 as f32)/255.0, (color.1 as f32)/255.0, (color.2 as f32)/255.0, *opacity);
                d2d.draw_quadratic_curve(start.0, start.1, ctrl.0, ctrl.1, end.0, end.1, col, *thickness);
            }
            DrawAction::Text { pos, width, text, color, font_size, has_shadow, has_background } => {
                let col = ((color.0 as f32)/255.0, (color.1 as f32)/255.0, (color.2 as f32)/255.0, 1.0);
                let allow_desktop_blur = matches!(
                    self.toolbar.canvas_mode,
                    CanvasMode::Transparent | CanvasMode::Blurred
                );
                let blur_bmp = if *has_background && allow_desktop_blur {
                    self.get_or_create_blur_bitmap(d2d, 0.45)
                } else {
                    None
                };
                let _ = d2d.draw_text_box_content(
                    text,
                    *pos,
                    *width,
                    col,
                    *font_size,
                    *has_shadow,
                    *has_background,
                    blur_bmp.as_ref(),
                    None,
                );
            }
            DrawAction::Blur { start, end, intensity } => {
                let l = start.0.min(end.0);
                let t = start.1.min(end.1);
                let r = start.0.max(end.0);
                let b = start.1.max(end.1);
                if let Some(blur_bmp) = self.get_or_create_blur_bitmap(d2d, *intensity) {
                    d2d.draw_bitmap_crop(&blur_bmp, l, t, r, b, l, t, r, b, 1.0);
                }
            }
        }
    }

    fn render_snip_overlay(&self, d2d: &D2DContext) {
        let sw = self.capture.width as f32;
        let sh = self.capture.height as f32;

        let rect = match self.snip_rect {
            Some(r) => r,
            None => {
                if self.is_snipping {
                    (
                        self.snip_start.0.min(self.draw_current.0),
                        self.snip_start.1.min(self.draw_current.1),
                        self.snip_start.0.max(self.draw_current.0),
                        self.snip_start.1.max(self.draw_current.1),
                    )
                } else {
                    d2d.fill_rectangle(0.0, 0.0, sw, sh, (0.0, 0.0, 0.0, 0.35));
                    let active_mon = crate::screen::get_focused_monitor(&self.capture.monitors)
                        .or_else(|| self.capture.monitors.first());
                    let (cx, top_y) = if let Some(m) = active_mon {
                        let mon_left = (m.x - self.capture.left) as f32;
                        let mon_top = (m.y - self.capture.top) as f32;
                        (mon_left + (m.width as f32) / 2.0, mon_top + 90.0)
                    } else {
                        (sw / 2.0, 90.0)
                    };
                    let hint = if self.toolbar.language == crate::i18n::Language::Hu {
                        "Jelölje ki a kívánt területet az egér húzásával..."
                    } else {
                        "Click and drag to select a region to snip..."
                    };
                    d2d.draw_text_simple(hint, cx - 250.0, top_y, cx + 250.0, top_y + 40.0, 16.0, (1.0, 1.0, 1.0, 0.9), true, true);
                    return;
                }
            }
        };

        let (sl, st, sr, sb) = rect;
        let dim_color = (0.0, 0.0, 0.0, 0.45);

        d2d.fill_rectangle(0.0, 0.0, sw, st, dim_color);
        d2d.fill_rectangle(0.0, sb, sw, sh, dim_color);
        d2d.fill_rectangle(0.0, st, sl, sb, dim_color);
        d2d.fill_rectangle(sr, st, sw, sb, dim_color);

        d2d.draw_rectangle(sl, st, sr, sb, (0.04, 0.52, 1.0, 0.95), 2.0);

        let w_px = (sr - sl).abs().round();
        let h_px = (sb - st).abs().round();
        let dim_text = format!("{:.0} × {:.0} px", w_px, h_px);
        let badge_w = 110.0;
        let badge_h = 24.0;
        let badge_y = if st >= 30.0 { st - badge_h - 4.0 } else { sb + 4.0 };
        d2d.fill_rounded_rectangle(sl, badge_y, sl + badge_w, badge_y + badge_h, 6.0, (0.1, 0.12, 0.16, 0.9));
        d2d.draw_text_simple(&dim_text, sl, badge_y, sl + badge_w, badge_y + badge_h, 11.0, (1.0, 1.0, 1.0, 1.0), true, true);

        if let Some((bar_rect, actions)) = self.layout_snip_bar() {
            // Drop shadow
            d2d.fill_rounded_rectangle(bar_rect.0 - 2.0, bar_rect.1 + 2.0, bar_rect.2 + 2.0, bar_rect.3 + 4.0, 10.0, (0.0, 0.0, 0.0, 0.35));
            // Frosted dark pill container
            d2d.fill_rounded_rectangle(bar_rect.0, bar_rect.1, bar_rect.2, bar_rect.3, 10.0, (0.09, 0.11, 0.15, 0.96));
            // Subtle highlight border
            d2d.draw_rounded_rectangle(bar_rect.0, bar_rect.1, bar_rect.2, bar_rect.3, 10.0, (1.0, 1.0, 1.0, 0.16), 1.0);

            for (act, (bl, bt, br, bb)) in actions {
                let is_hov = self.hovered_snip_action == Some(act);
                let (btn_l, btn_t, btn_r, btn_b) = if is_hov {
                    (bl - 1.5, bt - 1.5, br + 1.5, bb + 1.5)
                } else {
                    (bl, bt, br, bb)
                };

                match act {
                    SnipAction::Copy => {
                        let (bg, border, col) = if is_hov {
                            ((0.10, 0.60, 0.35, 0.45), (0.25, 0.85, 0.45, 0.90), (0.40, 1.0, 0.60, 1.0))
                        } else {
                            ((1.0, 1.0, 1.0, 0.06), (1.0, 1.0, 1.0, 0.10), (0.85, 0.88, 0.92, 1.0))
                        };
                        d2d.fill_rounded_rectangle(btn_l, btn_t, btn_r, btn_b, 7.0, bg);
                        d2d.draw_rounded_rectangle(btn_l, btn_t, btn_r, btn_b, 7.0, border, 1.2);
                        d2d.draw_clipboard_icon(btn_l + 16.0, (btn_t + btn_b) / 2.0, col, 1.5);
                        d2d.draw_text_simple(self.toolbar.language.snip_copy(), btn_l + 26.0, btn_t, btn_r - 4.0, btn_b, 12.0, col, is_hov, true);
                    }
                    SnipAction::CopyText => {
                        let (bg, border, col) = if is_hov {
                            ((0.35, 0.22, 0.85, 0.45), (0.55, 0.42, 1.0, 0.90), (0.75, 0.65, 1.0, 1.0))
                        } else {
                            ((1.0, 1.0, 1.0, 0.06), (1.0, 1.0, 1.0, 0.10), (0.85, 0.88, 0.92, 1.0))
                        };
                        d2d.fill_rounded_rectangle(btn_l, btn_t, btn_r, btn_b, 7.0, bg);
                        d2d.draw_rounded_rectangle(btn_l, btn_t, btn_r, btn_b, 7.0, border, 1.2);
                        d2d.draw_copy_text_icon(btn_l + 16.0, (btn_t + btn_b) / 2.0, col, 1.5);
                        d2d.draw_text_simple(self.toolbar.language.snip_copy_text(), btn_l + 26.0, btn_t, btn_r - 4.0, btn_b, 12.0, col, is_hov, true);
                    }
                    SnipAction::SavePng => {
                        let (bg, border, col) = if is_hov {
                            ((0.08, 0.48, 0.90, 0.45), (0.20, 0.70, 1.0, 0.90), (0.40, 0.85, 1.0, 1.0))
                        } else {
                            ((1.0, 1.0, 1.0, 0.06), (1.0, 1.0, 1.0, 0.10), (0.85, 0.88, 0.92, 1.0))
                        };
                        d2d.fill_rounded_rectangle(btn_l, btn_t, btn_r, btn_b, 7.0, bg);
                        d2d.draw_rounded_rectangle(btn_l, btn_t, btn_r, btn_b, 7.0, border, 1.2);
                        d2d.draw_save_icon(btn_l + 16.0, (btn_t + btn_b) / 2.0, col, 1.5);
                        d2d.draw_text_simple("PNG", btn_l + 26.0, btn_t, btn_r - 4.0, btn_b, 12.0, col, is_hov, true);
                    }
                    SnipAction::SavePdf => {
                        let (bg, border, col) = if is_hov {
                            ((0.85, 0.38, 0.12, 0.45), (1.0, 0.55, 0.22, 0.90), (1.0, 0.70, 0.40, 1.0))
                        } else {
                            ((1.0, 1.0, 1.0, 0.06), (1.0, 1.0, 1.0, 0.10), (0.85, 0.88, 0.92, 1.0))
                        };
                        d2d.fill_rounded_rectangle(btn_l, btn_t, btn_r, btn_b, 7.0, bg);
                        d2d.draw_rounded_rectangle(btn_l, btn_t, btn_r, btn_b, 7.0, border, 1.2);
                        d2d.draw_pdf_doc_icon(btn_l + 16.0, (btn_t + btn_b) / 2.0, col, 1.5);
                        d2d.draw_text_simple("PDF", btn_l + 26.0, btn_t, btn_r - 4.0, btn_b, 12.0, col, is_hov, true);
                    }
                    SnipAction::Cancel => {
                        let (bg, border, col) = if is_hov {
                            ((0.85, 0.20, 0.25, 0.45), (1.0, 0.35, 0.40, 0.90), (1.0, 0.55, 0.55, 1.0))
                        } else {
                            ((1.0, 1.0, 1.0, 0.06), (1.0, 1.0, 1.0, 0.10), (0.85, 0.88, 0.92, 1.0))
                        };
                        d2d.fill_rounded_rectangle(btn_l, btn_t, btn_r, btn_b, 7.0, bg);
                        d2d.draw_rounded_rectangle(btn_l, btn_t, btn_r, btn_b, 7.0, border, 1.2);
                        d2d.draw_close_icon(btn_l + 16.0, (btn_t + btn_b) / 2.0, 4.0, col, 1.5);
                        d2d.draw_text_simple(self.toolbar.language.snip_cancel(), btn_l + 26.0, btn_t, btn_r - 4.0, btn_b, 12.0, col, is_hov, true);
                    }
                }
            }
        }
    }

    pub fn handle_snip_click(&mut self, mx: f32, my: f32) -> bool {
        let (sl, st, sr, sb) = match self.snip_rect {
            Some(r) => r,
            None => return false,
        };

        let (_, actions) = match self.layout_snip_bar() {
            Some(res) => res,
            None => return false,
        };

        let clicked_act = actions.into_iter().find(|(_, r)| {
            mx >= r.0 && mx <= r.2 && my >= r.1 && my <= r.3
        }).map(|(act, _)| act);

        let act = match clicked_act {
            Some(a) => a,
            None => return false,
        };

        let full_bgra = self.capture_rendered_canvas();
        let full_w = self.capture.width;
        let full_h = self.capture.height;

        let x1 = sl.min(sr);
        let x2 = sl.max(sr);
        let y1 = st.min(sb);
        let y2 = st.max(sb);

        let cx = x1.round().clamp(0.0, (full_w.saturating_sub(1)) as f32) as u32;
        let cy = y1.round().clamp(0.0, (full_h.saturating_sub(1)) as f32) as u32;
        let cw = (x2 - x1).round().clamp(1.0, (full_w.saturating_sub(cx)) as f32) as u32;
        let ch = (y2 - y1).round().clamp(1.0, (full_h.saturating_sub(cy)) as f32) as u32;

        let cropped_bgra = crop_bgra(&full_bgra, full_w, full_h, cx, cy, cw, ch);

        match act {
            SnipAction::Copy => {
                copy_bgra_to_clipboard(self.hwnd, cw, ch, &cropped_bgra);
                self.show_toast(self.toolbar.language.toast_snip_copied());
                self.reset_after_snip();
                hide_overlay(self);
                true
            }
            SnipAction::CopyText => {
                if cw < 16 || ch < 16 {
                    self.show_toast(self.toolbar.language.toast_ocr_too_small());
                    return true;
                }

                let result = crate::ocr::recognize_text_from_bgra(cw, ch, &cropped_bgra);
                match result {
                    Ok(Some(text)) => {
                        crate::utils::copy_text_to_clipboard(self.hwnd, &text);
                        self.show_toast(self.toolbar.language.toast_ocr_copied());
                        crate::tray::show_tray_balloon(
                            "DrawIt",
                            self.toolbar.language.toast_ocr_copied(),
                        );
                        self.reset_after_snip();
                        hide_overlay(self);
                    }
                    Ok(None) => {
                        self.show_toast(self.toolbar.language.toast_ocr_no_text());
                        // Keep overlay open so user can re-select or try again
                    }
                    Err(_) => {
                        self.show_toast(self.toolbar.language.toast_ocr_failed());
                        // Keep overlay open on error
                    }
                }
                true
            }
            SnipAction::SavePng => {
                let rgba = bgra_to_rgba(&cropped_bgra);
                let def_name = self.toolbar.language.default_snip_name(&chrono_timestamp());
                let anchor = create_anchor_for_monitor_by_cursor(&self.capture, self.hwnd);
                let saved = save_png_dialog(anchor, &def_name, cw, ch, &rgba);
                unsafe { let _ = windows::Win32::UI::WindowsAndMessaging::DestroyWindow(anchor); }
                if saved.is_some() {
                    self.show_toast(self.toolbar.language.toast_snip_saved_png());
                    self.reset_after_snip();
                    hide_overlay(self);
                }
                true
            }
            SnipAction::SavePdf => {
                let rgba = bgra_to_rgba(&cropped_bgra);
                let def_name = self.toolbar.language.default_snip_pdf_name(&chrono_timestamp());
                let anchor = create_anchor_for_monitor_by_cursor(&self.capture, self.hwnd);
                let saved = save_pdf_dialog(anchor, &def_name, cw, ch, &rgba);
                unsafe { let _ = windows::Win32::UI::WindowsAndMessaging::DestroyWindow(anchor); }
                if saved.is_some() {
                    self.show_toast(self.toolbar.language.toast_snip_saved_pdf());
                    self.reset_after_snip();
                    hide_overlay(self);
                }
                true
            }
            SnipAction::Cancel => {
                self.show_toast(self.toolbar.language.toast_snip_cancelled());
                self.reset_after_snip();
                true
            }
        }
    }

    pub fn reset_after_snip(&mut self) {
        self.snip_rect = None;
        self.hovered_snip_action = None;
        self.active_spring_tool = None;
        self.base_tool = ToolMode::Freehand;
        self.toolbar.active_tool = ToolMode::Freehand;
    }

    /// Restores spring-loaded tool to `base_tool` when no spring or modifier key remains held.
    pub fn maybe_restore_spring_tool(&mut self) -> bool {
        unsafe {
            self.held_tool_keys
                .retain(|(k, _, _)| is_phys_down(*k as i32));
            if self.active_spring_tool.is_some() {
                let ctrl_down = is_phys_down(VK_CONTROL.0 as i32) && !is_phys_down(VK_RMENU.0 as i32);
                let shift_down = is_phys_down(VK_SHIFT.0 as i32);
                if self.held_tool_keys.is_empty() && !ctrl_down && !shift_down {
                    self.toolbar.active_tool = self.base_tool;
                    self.active_spring_tool = None;
                    self.on_tool_switched(self.base_tool);
                    return true;
                }
            }
        }
        false
    }

    /// Syncs the active color live whenever the manual hex input holds a valid 6-digit hex code.
    pub fn sync_color_from_hex_editor(&mut self) {
        if let Some(ed) = &self.toolbar.hex_editor {
            if let Some(rgb) = crate::utils::parse_hex_color(&ed.buffer) {
                self.toolbar.set_color_rgb(rgb);
                if let Some(txt) = &mut self.text_editor {
                    txt.color = rgb;
                }
            }
        }
    }

    /// Commits/normalizes the manual hex input and syncs `text_editor` color (or shows toast if invalid).
    pub fn finish_hex_editor_commit(&mut self) {
        match self.toolbar.commit_hex_editor() {
            Ok(rgb) => {
                if let Some(txt) = &mut self.text_editor {
                    txt.color = rgb;
                }
            }
            Err(()) => {
                if let Some(txt) = &mut self.text_editor {
                    txt.color = self.toolbar.color;
                }
                self.show_toast(self.toolbar.language.toast_hex_invalid());
            }
        }
    }

    /// Copies the active hex color (or valid manual input) to the clipboard and triggers visual feedback.
    pub fn copy_active_hex_to_clipboard(&mut self, close_editor: bool) {
        let mut edited_rgb: Option<(u8, u8, u8)> = None;
        let mut close_now = close_editor;
        if let Some(ed) = &self.toolbar.hex_editor {
            if let Some(rgb) = crate::utils::parse_hex_color_flexible(&ed.buffer) {
                edited_rgb = Some(rgb);
            } else {
                close_now = false;
            }
        }
        if let Some(rgb) = edited_rgb {
            self.toolbar.set_color_rgb(rgb);
            if let Some(txt) = &mut self.text_editor {
                txt.color = rgb;
            }
            if close_now {
                self.toolbar.hex_editor = None;
            } else if let Some(ed) = &mut self.toolbar.hex_editor {
                ed.original_color = rgb;
            }
        }

        let hex = self.toolbar.formatted_hex();
        copy_text_to_clipboard(self.hwnd, &hex);
        self.toolbar.hex_copied_until =
            Some(std::time::Instant::now() + std::time::Duration::from_millis(1500));
        unsafe {
            let _ = SetTimer(self.hwnd, TIMER_HEX_COPIED, 1550, None);
        }
        self.show_toast(&self.toolbar.language.toast_hex_copied(&hex));
    }

    /// Clears transient held keys, pending click timers, and active mouse captures on focus loss.
    pub fn on_focus_lost(&mut self) {
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_DBLCLICK_TEXT);
            let _ = KillTimer(self.hwnd, TIMER_HEX_COPIED);
            if self.is_drawing
                || self.is_snipping
                || self.is_creating_text_box
                || self.is_dragging_toolbar
                || self.is_dragging_hue
                || self.is_dragging_lightness
                || self.text_drag_mode != TextDragMode::None
            {
                let _ = ReleaseCapture();
            }
        }
        self.toolbar.cancel_hex_editor();
        self.toolbar.hex_copied_until = None;
        self.held_tool_keys.clear();
        self.ctrl_used_for_shortcut = false;
        self.pending_dblclick = None;
        self.pre_click_snapshot = None;
        self.is_drawing = false;
        self.current_points.clear();
        self.is_snipping = false;
        self.is_creating_text_box = false;
        self.is_dragging_toolbar = false;
        self.is_dragging_hue = false;
        self.is_dragging_lightness = false;
        self.text_drag_mode = TextDragMode::None;
        if self.active_spring_tool.take().is_some() {
            self.toolbar.active_tool = self.base_tool;
            self.on_tool_switched(self.base_tool);
        }
        self.render();
    }
}

fn chrono_timestamp() -> String {
    use std::time::SystemTime;
    let dur = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default();
    format!("{}", dur.as_secs())
}

fn handle_escape_press(state: &mut OverlayState) {
    unsafe {
        let _ = KillTimer(state.hwnd, TIMER_DBLCLICK_TEXT);
    }
    state.pending_dblclick = None;
    state.pre_click_snapshot = None;

    if state.rebinding_tool.is_some() {
        state.rebinding_tool = None;
        state.render();
    } else if state.active_modal != ActiveModal::None {
        state.active_modal = ActiveModal::None;
        state.hovered_modal_btn = None;
        state.render();
    } else if state.toolbar.active_tool == ToolMode::Pipette {
        state.toolbar.active_tool = state.previous_tool_before_pipette;
        state.on_tool_switched(state.toolbar.active_tool);
        state.pipette_buffer = None;
        state.show_toast(state.toolbar.language.toast_pipette_cancelled());
        state.render();
    } else if state.toolbar.cancel_hex_editor() {
        if let Some(ed) = &mut state.text_editor {
            ed.color = state.toolbar.color;
        }
        state.render();
    } else if state.toolbar.dismiss_popup() {
        if let Some(ed) = &mut state.text_editor {
            ed.color = state.toolbar.color;
        }
        state.render();
    } else if state.snip_rect.is_some() {
        state.snip_rect = None;
        state.render();
    } else if state.text_editor.is_some() {
        // Esc saves & closes text editing and returns to the normal drawing canvas
        state.commit_text_if_any();
        state.render();
    } else if state.curve_phase != CurvePhase::Idle {
        state.curve_phase = CurvePhase::Idle;
        state.render();
    } else {
        hide_overlay(state);
    }
}

pub unsafe extern "system" fn overlay_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut OverlayState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state = &mut *ptr;

    match msg {
        WM_KILLFOCUS => {
            state.on_focus_lost();
            LRESULT(0)
        }

        WM_ACTIVATE => {
            if (wparam.0 & 0xFFFF) == 0 {
                state.on_focus_lost();
            }
            LRESULT(0)
        }

        WM_SYSKEYDOWN => {
            let key = wparam.0 as u32;
            if key == VK_MENU.0 as u32
                && state.active_spring_tool == Some(ToolMode::Arrow)
                && !state.is_drawing
            {
                state.toolbar.active_tool = state.base_tool;
                state.active_spring_tool = None;
                state.render();
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }

        WM_ERASEBKGND => LRESULT(1),

        WM_PAINT => {
            state.render();
            LRESULT(0)
        }

        WM_TIMER => {
            if wparam.0 == 9999 {
                if std::time::Instant::now() >= state.toast_until {
                    state.toast_message = None;
                    let _ = KillTimer(hwnd, 9999);
                    state.render();
                }
            } else if wparam.0 == TIMER_TEXT_CARET {
                if state.text_editor.is_some() || state.toolbar.hex_editor.is_some() {
                    if state.text_editor.is_some() {
                        state.text_cursor_visible = !state.text_cursor_visible;
                    }
                    if state.toolbar.hex_editor.is_some() {
                        state.toolbar.hex_caret_visible = !state.toolbar.hex_caret_visible;
                    }
                    state.render();
                } else {
                    let _ = KillTimer(hwnd, TIMER_TEXT_CARET);
                }
            } else if wparam.0 == TIMER_HEX_COPIED {
                let _ = KillTimer(hwnd, TIMER_HEX_COPIED);
                state.toolbar.hex_copied_until = None;
                state.render();
            } else if wparam.0 == TIMER_DBLCLICK_TEXT {
                let _ = KillTimer(hwnd, TIMER_DBLCLICK_TEXT);
                if let Some(pending) = state.pending_dblclick.take() {
                    if pending.deferred_new_text && state.text_editor.is_none() {
                        state.open_new_text_box(pending.pos, 360.0);
                        state.render();
                    }
                }
            }
            LRESULT(0)
        }

        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) as i16) as i32;
            let step = if delta > 0 { 1.0 } else { -1.0 };
            let mult = (delta.abs() / 120).max(1) as f32;

            if state.toolbar.active_tool == ToolMode::Blur && state.text_editor.is_none() {
                let change = step * mult * 0.05;
                let new_intensity = (state.blur_intensity + change).clamp(0.10, 1.00);
                state.update_blur_intensity(new_intensity);
                let pct = (state.blur_intensity * 100.0).round() as u32;
                state.show_toast(&state.toolbar.language.toast_blur_intensity(pct));
            } else {
                state.toolbar.thickness = (state.toolbar.thickness + step * mult).clamp(1.0, 32.0);

                if state.toolbar.active_tool == ToolMode::Text || state.text_editor.is_some() {
                    let font_size = state.toolbar.thickness * 3.5 + 14.0;
                    if let Some(ed) = &mut state.text_editor {
                        ed.font_size = font_size;
                    }
                    state.show_toast(&state.toolbar.language.toast_stroke_font_size(state.toolbar.thickness, font_size));
                } else {
                    state.show_toast(&state.toolbar.language.toast_stroke_size(state.toolbar.thickness));
                }
            }
            state.render();
            LRESULT(0)
        }

        WM_MOUSEMOVE => {
            let mx = (lparam.0 & 0xFFFF) as i16 as f32;
            let my = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            let prev_pos = state.draw_current;
            state.draw_current = (mx, my);

            // Active in-app modal (Help / About) button hover check
            if state.active_modal != ActiveModal::None {
                let prev_hov = state.hovered_modal_btn;
                state.hovered_modal_btn = None;
                if let Some((_, close, act)) = state.get_modal_layout() {
                    if mx >= close.0 && mx <= close.2 && my >= close.1 && my <= close.3 {
                        state.hovered_modal_btn = Some(ModalButton::Close);
                    } else if mx >= act.0 && mx <= act.2 && my >= act.1 && my <= act.3 {
                        state.hovered_modal_btn = Some(ModalButton::Action);
                    }
                }
                if state.hovered_modal_btn != prev_hov {
                    state.render();
                }
                return LRESULT(0);
            }

            // Dragging Hue bar
            if state.is_dragging_hue {
                if let Some(r) = state.toolbar.get_hue_bar_rect() {
                    let frac = ((mx - r.0) / (r.2 - r.0)).clamp(0.0, 1.0);
                    state.toolbar.set_hue_fraction(frac);
                    if let Some(ed) = &mut state.text_editor {
                        ed.color = state.toolbar.color;
                    }
                    state.render();
                    return LRESULT(0);
                }
            }

            // Dragging Lightness bar
            if state.is_dragging_lightness {
                if let Some(r) = state.toolbar.get_lightness_bar_rect() {
                    let frac = ((mx - r.0) / (r.2 - r.0)).clamp(0.0, 1.0);
                    state.toolbar.set_lightness_fraction(frac);
                    if let Some(ed) = &mut state.text_editor {
                        ed.color = state.toolbar.color;
                    }
                    state.render();
                    return LRESULT(0);
                }
            }

            // Pipette mode: render loupe and hide cursor
            if state.toolbar.active_tool == ToolMode::Pipette {
                SetCursor(HCURSOR(ptr::null_mut()));
                state.render();
                return LRESULT(0);
            }

            // Snip bar button hover check
            let prev_snip_act = state.hovered_snip_action;
            if let Some((_, actions)) = state.layout_snip_bar() {
                state.hovered_snip_action = actions.into_iter().find(|(_, r)| {
                    mx >= r.0 && mx <= r.2 && my >= r.1 && my <= r.3
                }).map(|(act, _)| act);
            } else {
                state.hovered_snip_action = None;
            }
            if prev_snip_act != state.hovered_snip_action {
                state.render();
            }

            // 1. Toolbar dragging (ONLY from GripHandle)
            if state.is_dragging_toolbar {
                state.toolbar.x = state.drag_start_bar.0 + (mx - state.drag_start_mouse.0);
                state.toolbar.y = state.drag_start_bar.1 + (my - state.drag_start_mouse.1);
                state.render();
                return LRESULT(0);
            }

            // 1b. Active Text Box Move / Resize dragging
            if state.text_drag_mode != TextDragMode::None {
                let start_mx = state.text_drag_start_mouse.0;
                let start_my = state.text_drag_start_mouse.1;
                let start_x = state.text_drag_start_pos.0;
                let start_y = state.text_drag_start_pos.1;
                let start_w = state.text_drag_start_width;
                if let Some(ed) = &mut state.text_editor {
                    match state.text_drag_mode {
                        TextDragMode::MovingBox => {
                            ed.pos.0 = start_x + (mx - start_mx);
                            ed.pos.1 = start_y + (my - start_my);
                        }
                        TextDragMode::ResizingRight => {
                            ed.width = (start_w + (mx - start_mx)).clamp(120.0, 1800.0);
                        }
                        TextDragMode::ResizingLeft => {
                            let new_w = (start_w - (mx - start_mx)).clamp(120.0, 1800.0);
                            ed.pos.0 = start_x + (start_w - new_w);
                            ed.width = new_w;
                        }
                        TextDragMode::None => {}
                    }
                    state.render();
                }
                return LRESULT(0);
            }

            // 1c. Drag-to-Create TextBox preview
            if state.is_creating_text_box {
                state.render();
                return LRESULT(0);
            }

            // 2. Toolbar & popup hover update (pure, no mutation of open popups)
            let prev_item = state.toolbar.hovered_item;
            let prev_act = state.toolbar.hovered_action;
            state.toolbar.update_hover(mx, my);
            if prev_item != state.toolbar.hovered_item || prev_act != state.toolbar.hovered_action {
                state.render();
            }

            // 2b. Active Text Box hover zone update
            let prev_text_zone = state.hovered_text_zone;
            state.hovered_text_zone = if state.text_editor.is_some() && !state.toolbar.is_inside(mx, my) {
                state.hit_text_editor_zone(mx, my)
            } else {
                None
            };
            if prev_text_zone != state.hovered_text_zone {
                state.render();
            }

            // 3. Drawing interactions
            if state.is_drawing {
                if state.toolbar.active_tool == ToolMode::Freehand {
                    state.current_points.push((mx, my));
                }
                state.render();
                return LRESULT(0);
            }

            // 4. Snipping in progress
            if state.is_snipping {
                state.render();
                return LRESULT(0);
            }

            // 5. Curve bending in progress
            if let CurvePhase::Bending { .. } = state.curve_phase {
                state.render();
                return LRESULT(0);
            }

            let is_drawing_tool = state.text_editor.is_none() && matches!(
                state.toolbar.active_tool,
                ToolMode::Freehand
                    | ToolMode::Line
                    | ToolMode::Rectangle
                    | ToolMode::FilledRectangle
                    | ToolMode::Circle
                    | ToolMode::Arrow
                    | ToolMode::NumberedBadge
                    | ToolMode::Curve
                    | ToolMode::Blur
            );
            let is_over_toolbar = state.toolbar.is_inside(mx, my);
            let is_over_snip = state.is_over_snip_bar(mx, my);

            let was_on_canvas_drawing = is_drawing_tool
                && !state.toolbar.is_inside(prev_pos.0, prev_pos.1)
                && !state.is_over_snip_bar(prev_pos.0, prev_pos.1);
            let is_on_canvas_drawing = is_drawing_tool && !is_over_toolbar && !is_over_snip;

            // When hovering canvas in drawing mode, animate custom brush cursor (+ / dot)
            if is_on_canvas_drawing {
                if prev_pos != (mx, my) {
                    state.render();
                }
                SetCursor(HCURSOR(ptr::null_mut()));
                return LRESULT(0);
            } else if was_on_canvas_drawing {
                // Left canvas drawing area, re-render to remove brush indicator
                state.render();
            }

            // Update standard mouse cursor when outside drawing canvas
            if let Some(zone) = state.hovered_text_zone {
                match zone {
                    TextHoverZone::ResizeLeft | TextHoverZone::ResizeRight => SetCursor(state.h_sizewe),
                    TextHoverZone::MoveGrip => SetCursor(state.h_sizeall),
                    TextHoverZone::ShadowBtn | TextHoverZone::BgBtn | TextHoverZone::DoneBtn => SetCursor(state.h_hand),
                    TextHoverZone::InsideText => SetCursor(state.h_ibeam),
                };
            } else if state.hovered_snip_action.is_some() {
                SetCursor(state.h_hand);
            } else if is_over_snip {
                SetCursor(state.h_arrow);
            } else if state.toolbar.hovered_item == Some(ToolbarItem::GripHandle) {
                SetCursor(state.h_sizeall);
            } else if state.toolbar.hovered_action.is_some() || state.toolbar.hovered_item.is_some() {
                SetCursor(state.h_hand);
            } else if is_over_toolbar {
                SetCursor(state.h_arrow);
            } else if state.toolbar.active_tool == ToolMode::Text {
                SetCursor(state.h_ibeam);
            } else if state.toolbar.active_tool == ToolMode::Snip {
                SetCursor(state.h_cross);
            } else {
                SetCursor(state.h_arrow);
            }

            LRESULT(0)
        }

        WM_SETCURSOR => {
            let hit = (lparam.0 & 0xFFFF) as u32;
            if hit == 1 { // HTCLIENT
                if state.active_modal != ActiveModal::None {
                    if state.hovered_modal_btn.is_some() {
                        SetCursor(state.h_hand);
                    } else {
                        SetCursor(state.h_arrow);
                    }
                    return LRESULT(1);
                }
                let mx = state.draw_current.0;
                let my = state.draw_current.1;
                if state.toolbar.active_tool == ToolMode::Pipette {
                    SetCursor(HCURSOR(ptr::null_mut()));
                    return LRESULT(1);
                }
                let is_drawing_tool = state.text_editor.is_none() && matches!(
                    state.toolbar.active_tool,
                    ToolMode::Freehand
                        | ToolMode::Line
                        | ToolMode::Rectangle
                        | ToolMode::FilledRectangle
                        | ToolMode::Circle
                        | ToolMode::Arrow
                        | ToolMode::NumberedBadge
                        | ToolMode::Curve
                        | ToolMode::Blur
                );
                let is_over_toolbar = state.toolbar.is_inside(mx, my);
                let is_over_snip = state.is_over_snip_bar(mx, my);

                if state.text_drag_mode == TextDragMode::MovingBox {
                    SetCursor(state.h_sizeall);
                } else if state.text_drag_mode == TextDragMode::ResizingLeft || state.text_drag_mode == TextDragMode::ResizingRight {
                    SetCursor(state.h_sizewe);
                } else if let Some(zone) = state.hovered_text_zone {
                    match zone {
                        TextHoverZone::ResizeLeft | TextHoverZone::ResizeRight => SetCursor(state.h_sizewe),
                        TextHoverZone::MoveGrip => SetCursor(state.h_sizeall),
                        TextHoverZone::ShadowBtn | TextHoverZone::BgBtn | TextHoverZone::DoneBtn => SetCursor(state.h_hand),
                        TextHoverZone::InsideText => SetCursor(state.h_ibeam),
                    };
                } else if state.hovered_snip_action.is_some() {
                    SetCursor(state.h_hand);
                } else if is_over_snip {
                    SetCursor(state.h_arrow);
                } else if state.toolbar.hovered_item == Some(ToolbarItem::GripHandle) {
                    SetCursor(state.h_sizeall);
                } else if state.toolbar.hovered_item == Some(ToolbarItem::Undo) && !state.toolbar.can_undo {
                    SetCursor(state.h_arrow);
                } else if state.toolbar.hovered_item == Some(ToolbarItem::Redo) && !state.toolbar.can_redo {
                    SetCursor(state.h_arrow);
                } else if state.toolbar.hovered_action == Some(PopupAction::EditHexInput) {
                    SetCursor(state.h_ibeam);
                } else if state.toolbar.hovered_action.is_some() || state.toolbar.hovered_item.is_some() {
                    SetCursor(state.h_hand);
                } else if is_over_toolbar {
                    SetCursor(state.h_arrow);
                } else if state.toolbar.active_tool == ToolMode::Text {
                    SetCursor(state.h_ibeam);
                } else if state.toolbar.active_tool == ToolMode::Snip {
                    SetCursor(state.h_cross);
                } else if is_drawing_tool {
                    SetCursor(HCURSOR(ptr::null_mut()));
                } else {
                    SetCursor(state.h_arrow);
                }
                return LRESULT(1);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }

        WM_LBUTTONDOWN => {
            let _ = SetFocus(hwnd);
            let mx = (lparam.0 & 0xFFFF) as i16 as f32;
            let my = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;

            // Handle active in-app modal (Help / About / Settings)
            if state.active_modal != ActiveModal::None {
                if let Some((card, close, act)) = state.get_modal_layout() {
                    // Click on close button (✕)
                    if mx >= close.0 && mx <= close.2 && my >= close.1 && my <= close.3 {
                        state.active_modal = ActiveModal::None;
                        state.hovered_modal_btn = None;
                        state.rebinding_tool = None;
                        state.render();
                        return LRESULT(0);
                    }

                    // Click on action button ("Rendben" / "Bezárás" / "Mentés és Bezárás")
                    if mx >= act.0 && mx <= act.2 && my >= act.1 && my <= act.3 {
                        if state.active_modal == ActiveModal::Settings {
                            crate::settings::save_settings(&state.temp_settings);
                            state.toolbar.language = state.temp_settings.language;
                            state.show_toast(state.temp_settings.language.toast_settings_saved());
                        }
                        state.active_modal = ActiveModal::None;
                        state.hovered_modal_btn = None;
                        state.rebinding_tool = None;
                        state.render();
                        return LRESULT(0);
                    }

                    // Settings modal controls
                    if state.active_modal == ActiveModal::Settings {
                        if let Some(ctrls) = state.get_settings_controls() {
                            // Check tab switch clicks
                            let clicked_tab = ctrls.tab_rects.iter()
                                .find(|(_, r)| mx >= r.0 && mx <= r.2 && my >= r.1 && my <= r.3)
                                .map(|(t, _)| *t);
                            if let Some(t) = clicked_tab {
                                state.settings_tab = t;
                                state.rebinding_tool = None;
                                state.render();
                                return LRESULT(0);
                            }

                            if state.settings_tab == 0 {
                                let clicked_lang = ctrls.lang_rects.iter()
                                    .find(|(_, r)| mx >= r.0 && mx <= r.2 && my >= r.1 && my <= r.3)
                                    .map(|(l, _)| *l);
                                if let Some(l) = clicked_lang {
                                    state.temp_settings.language = l;
                                    state.render();
                                    return LRESULT(0);
                                }

                                let clicked_opt = ctrls.hk_rects.iter()
                                    .find(|(_, r)| mx >= r.0 && mx <= r.2 && my >= r.1 && my <= r.3)
                                    .map(|(opt, _)| opt.clone());
                                if let Some(opt) = clicked_opt {
                                    state.temp_settings.global_hotkey = opt;
                                    state.render();
                                    return LRESULT(0);
                                }

                                if mx >= ctrls.auto_r.0 && mx <= ctrls.auto_r.2 && my >= ctrls.auto_r.1 && my <= ctrls.auto_r.3 {
                                    state.temp_settings.autostart = !state.temp_settings.autostart;
                                    state.render();
                                    return LRESULT(0);
                                }

                                if mx >= ctrls.upd_r.0 && mx <= ctrls.upd_r.2 && my >= ctrls.upd_r.1 && my <= ctrls.upd_r.3 {
                                    #[cfg(feature = "store")]
                                    {
                                        crate::updater::prompt_and_update(state.hwnd, true);
                                    }
                                    #[cfg(not(feature = "store"))]
                                    {
                                        state.temp_settings.check_updates = !state.temp_settings.check_updates;
                                    }
                                    state.render();
                                    return LRESULT(0);
                                }
                            } else {
                                // Tab 1: Keybindings
                                let clicked_tool = ctrls.tool_key_rects.iter()
                                    .find(|(_, r)| mx >= r.0 && mx <= r.2 && my >= r.1 && my <= r.3)
                                    .map(|(t, _)| *t);
                                if let Some(tool) = clicked_tool {
                                    state.rebinding_tool = Some(tool);
                                    state.render();
                                    return LRESULT(0);
                                }

                                if mx >= ctrls.reset_kb_r.0 && mx <= ctrls.reset_kb_r.2 && my >= ctrls.reset_kb_r.1 && my <= ctrls.reset_kb_r.3 {
                                    state.temp_settings.keybindings = crate::models::ToolKeybindings::default();
                                    state.rebinding_tool = None;
                                    state.show_toast(state.temp_settings.language.toast_kb_reset());
                                    state.render();
                                    return LRESULT(0);
                                }
                            }
                        }
                    }

                    // Click inside card (consume)
                    if mx >= card.0 && mx <= card.2 && my >= card.1 && my <= card.3 {
                        return LRESULT(0);
                    }
                    // Click outside card (backdrop dismiss)
                    state.active_modal = ActiveModal::None;
                    state.hovered_modal_btn = None;
                    state.rebinding_tool = None;
                    state.render();
                    return LRESULT(0);
                }
            }

            // Pipette mode click to sample color
            if state.toolbar.active_tool == ToolMode::Pipette {
                let (r, g, b) = state.sample_color_at(mx, my);
                state.toolbar.set_color_rgb((r, g, b));
                if let Some(ed) = &mut state.text_editor {
                    ed.color = state.toolbar.color;
                }
                let prev_tool = state.previous_tool_before_pipette;
                state.toolbar.active_tool = prev_tool;
                state.on_tool_switched(prev_tool);
                state.pipette_buffer = None;
                state.show_toast(&state.toolbar.language.toast_pipette_sampled(r, g, b, prev_tool.label(state.toolbar.language)));
                state.render();
                return LRESULT(0);
            }

            // Active Text Box UI interactions (Mini-bar, Move grip, Resize handles, Inside cursor)
            if state.text_editor.is_some() && !state.toolbar.is_inside(mx, my) {
                if let Some(zone) = state.hit_text_editor_zone(mx, my) {
                    match zone {
                        TextHoverZone::ShadowBtn => {
                            if let Some(ed) = &mut state.text_editor {
                                ed.has_shadow = !ed.has_shadow;
                                state.text_default_shadow = ed.has_shadow;
                            }
                            state.render();
                            return LRESULT(0);
                        }
                        TextHoverZone::BgBtn => {
                            if let Some(ed) = &mut state.text_editor {
                                ed.has_background = !ed.has_background;
                                state.text_default_background = ed.has_background;
                            }
                            state.render();
                            return LRESULT(0);
                        }
                        TextHoverZone::DoneBtn => {
                            state.commit_text_if_any();
                            state.render();
                            return LRESULT(0);
                        }
                        TextHoverZone::MoveGrip => {
                            if let Some(ed) = &state.text_editor {
                                state.text_drag_mode = TextDragMode::MovingBox;
                                state.text_drag_start_mouse = (mx, my);
                                state.text_drag_start_pos = ed.pos;
                                state.text_drag_start_width = ed.width;
                                SetCapture(hwnd);
                            }
                            return LRESULT(0);
                        }
                        TextHoverZone::ResizeLeft => {
                            if let Some(ed) = &state.text_editor {
                                state.text_drag_mode = TextDragMode::ResizingLeft;
                                state.text_drag_start_mouse = (mx, my);
                                state.text_drag_start_pos = ed.pos;
                                state.text_drag_start_width = ed.width;
                                SetCapture(hwnd);
                            }
                            return LRESULT(0);
                        }
                        TextHoverZone::ResizeRight => {
                            if let Some(ed) = &state.text_editor {
                                state.text_drag_mode = TextDragMode::ResizingRight;
                                state.text_drag_start_mouse = (mx, my);
                                state.text_drag_start_pos = ed.pos;
                                state.text_drag_start_width = ed.width;
                                SetCapture(hwnd);
                            }
                            return LRESULT(0);
                        }
                        TextHoverZone::InsideText => {
                            if let (Some(d2d), Some(ed)) = (&state.d2d, &mut state.text_editor) {
                                let rel_x = mx - ed.pos.0;
                                let rel_y = my - ed.pos.1;
                                ed.cursor_idx = d2d.hit_test_text_box_point(&ed.text, ed.width, ed.font_size, rel_x, rel_y);
                                ed.select_all = false;
                                state.text_cursor_visible = true;
                            }
                            state.render();
                            return LRESULT(0);
                        }
                    }
                }
            }

            // Check snip action bar click first if snip rect is visible
            if state.toolbar.active_tool == ToolMode::Snip && state.handle_snip_click(mx, my) {
                if IS_OVERLAY_OPEN.load(Ordering::SeqCst) {
                    state.render();
                }
                return LRESULT(0);
            }

            // Curve Phase 2: If we were bending, clicking commits the curve!
            if let CurvePhase::Bending { start, end } = state.curve_phase {
                let ctrl_x = 2.0 * mx - 0.5 * (start.0 + end.0);
                let ctrl_y = 2.0 * my - 0.5 * (start.1 + end.1);
                state.history.push(DrawAction::Curve {
                    start,
                    ctrl: (ctrl_x, ctrl_y),
                    end,
                    color: state.toolbar.color,
                    thickness: state.toolbar.thickness,
                    opacity: state.toolbar.opacity,
                });
                state.curve_phase = CurvePhase::Idle;
                state.show_toast(state.toolbar.language.toast_curve_locked());
                state.render();
                return LRESULT(0);
            }

            // Hit-test toolbar and open popups
            let hit = state.toolbar.hit_test(mx, my);
            if !matches!(hit, HitTestResult::Miss) {
                let _ = KillTimer(hwnd, TIMER_DBLCLICK_TEXT);
                state.pending_dblclick = None;
                state.pre_click_snapshot = None;
            }

            match hit {
                HitTestResult::OutsidePopupDismissed => {
                    if let Some(ed) = &mut state.text_editor {
                        ed.color = state.toolbar.color;
                    }
                    // Clicked on blank canvas outside: popup was dismissed, do not draw or drag
                    state.render();
                    return LRESULT(0);
                }

                HitTestResult::ToolbarBackground => {
                    if state.toolbar.hex_editor.is_some() {
                        state.finish_hex_editor_commit();
                        state.render();
                    }
                    return LRESULT(0);
                }

                HitTestResult::Item(ToolbarItem::GripHandle) => {
                    state.is_dragging_toolbar = true;
                    state.drag_start_mouse = (mx, my);
                    state.drag_start_bar = (state.toolbar.x, state.toolbar.y);
                    SetCapture(hwnd);
                    return LRESULT(0);
                }

                HitTestResult::Item(ToolbarItem::LogoButton) => {
                    state.toolbar.open_popup = if state.toolbar.open_popup == OpenPopup::LogoMenu {
                        OpenPopup::None
                    } else {
                        OpenPopup::LogoMenu
                    };
                    state.render();
                    return LRESULT(0);
                }

                HitTestResult::Item(ToolbarItem::Tool(mode)) => {
                    state.commit_text_if_any();
                    if mode == ToolMode::Rectangle && state.toolbar.active_tool == ToolMode::Rectangle {
                        state.toolbar.active_tool = ToolMode::FilledRectangle;
                        state.show_toast(state.toolbar.language.toast_filled_rect_selected());
                    } else if mode == ToolMode::FilledRectangle && state.toolbar.active_tool == ToolMode::FilledRectangle {
                        state.toolbar.active_tool = ToolMode::Rectangle;
                        state.show_toast(state.toolbar.language.toast_rect_selected());
                    } else {
                        state.toolbar.active_tool = mode;
                    }
                    state.base_tool = state.toolbar.active_tool;
                    state.active_spring_tool = None;
                    state.snip_rect = None;
                    state.curve_phase = CurvePhase::Idle;
                    state.toolbar.dismiss_popup();
                    state.on_tool_switched(state.toolbar.active_tool);
                    state.render();
                    return LRESULT(0);
                }

                HitTestResult::Item(ToolbarItem::ColorButton) => {
                    state.toolbar.open_popup = if state.toolbar.open_popup == OpenPopup::ColorPicker {
                        OpenPopup::None
                    } else {
                        OpenPopup::ColorPicker
                    };
                    state.render();
                    return LRESULT(0);
                }

                HitTestResult::Item(ToolbarItem::Undo) => {
                    state.commit_text_if_any();
                    if !state.history.actions.is_empty() {
                        state.history.undo();
                        state.show_toast(state.toolbar.language.toast_undo());
                        state.render();
                    } else {
                        state.render();
                    }
                    return LRESULT(0);
                }

                HitTestResult::Item(ToolbarItem::Redo) => {
                    if !state.history.redo_stack.is_empty() {
                        state.history.redo();
                        state.show_toast(state.toolbar.language.toast_redo());
                        state.render();
                    }
                    return LRESULT(0);
                }

                HitTestResult::Item(ToolbarItem::Clear) => {
                    let _ = KillTimer(hwnd, TIMER_TEXT_CARET);
                    let _ = KillTimer(hwnd, TIMER_DBLCLICK_TEXT);
                    state.history.clear();
                    state.history.reset_counter();
                    state.text_editor = None;
                    state.pending_dblclick = None;
                    state.snip_rect = None;
                    state.curve_phase = CurvePhase::Idle;
                    state.show_toast(state.toolbar.language.toast_clear());
                    state.render();
                    return LRESULT(0);
                }

                HitTestResult::Item(ToolbarItem::CanvasModeButton) => {
                    state.toolbar.open_popup = if state.toolbar.open_popup == OpenPopup::CanvasMode {
                        OpenPopup::None
                    } else {
                        OpenPopup::CanvasMode
                    };
                    state.render();
                    return LRESULT(0);
                }

                HitTestResult::Item(ToolbarItem::SnipButton) => {
                    state.commit_text_if_any();
                    state.toolbar.active_tool = ToolMode::Snip;
                    state.base_tool = ToolMode::Snip;
                    state.active_spring_tool = None;
                    state.snip_rect = None;
                    state.curve_phase = CurvePhase::Idle;
                    state.toolbar.dismiss_popup();
                    state.render();
                    return LRESULT(0);
                }

                HitTestResult::Item(ToolbarItem::SaveDisplayButton) => {
                    state.toolbar.open_popup = if state.toolbar.open_popup == OpenPopup::SaveDisplay {
                        OpenPopup::None
                    } else {
                        OpenPopup::SaveDisplay
                    };
                    state.render();
                    return LRESULT(0);
                }

                HitTestResult::Item(ToolbarItem::CloseButton) => {
                    hide_overlay(state);
                    return LRESULT(0);
                }

                HitTestResult::Popup(act) => {
                    if !matches!(act, PopupAction::EditHexInput | PopupAction::CopyHex)
                        && state.toolbar.hex_editor.is_some()
                    {
                        state.finish_hex_editor_commit();
                    }
                    match act {
                        PopupAction::Help => {
                            state.toolbar.dismiss_popup();
                            crate::dialog::show_dialog(ActiveModal::Help);
                        }
                        PopupAction::Settings => {
                            state.toolbar.dismiss_popup();
                            crate::dialog::show_dialog(ActiveModal::Settings);
                        }
                        PopupAction::CheckUpdates => {
                            state.toolbar.dismiss_popup();
                            crate::updater::prompt_and_update(state.hwnd, true);
                        }
                        PopupAction::About => {
                            state.toolbar.dismiss_popup();
                            crate::dialog::show_dialog(ActiveModal::About);
                        }
                        PopupAction::ExitApp => {
                            hide_overlay(state);
                        }
                        PopupAction::SelectColor(rgb) => {
                            state.toolbar.set_color_rgb(rgb);
                            if let Some(ed) = &mut state.text_editor {
                                ed.color = state.toolbar.color;
                            }
                            state.show_toast(state.toolbar.language.toast_color_selected());
                        }
                        PopupAction::HueBar(frac) => {
                            state.is_dragging_hue = true;
                            state.toolbar.set_hue_fraction(frac);
                            if let Some(ed) = &mut state.text_editor {
                                ed.color = state.toolbar.color;
                            }
                            unsafe { SetCapture(hwnd); }
                            state.render();
                            return LRESULT(0);
                        }
                        PopupAction::LightnessBar(frac) => {
                            state.is_dragging_lightness = true;
                            state.toolbar.set_lightness_fraction(frac);
                            if let Some(ed) = &mut state.text_editor {
                                ed.color = state.toolbar.color;
                            }
                            unsafe { SetCapture(hwnd); }
                            state.render();
                            return LRESULT(0);
                        }
                        PopupAction::EditHexInput => {
                            if state.toolbar.hex_editor.is_none() {
                                state.toolbar.open_hex_editor();
                                let _ = SetTimer(hwnd, TIMER_TEXT_CARET, 530, None);
                            } else {
                                let text_l = state
                                    .toolbar
                                    .layout_popup()
                                    .and_then(|(_, acts)| {
                                        acts.into_iter()
                                            .find(|(a, _)| *a == PopupAction::EditHexInput)
                                            .map(|(_, r)| r.0 + 17.0)
                                    })
                                    .unwrap_or(mx);
                                if let (Some(d2d), Some(ed)) = (&state.d2d, &mut state.toolbar.hex_editor) {
                                    ed.select_all = false;
                                    let rel = (mx - text_l).max(0.0);
                                    let mut best_idx = ed.buffer.len();
                                    let mut best_dist = f32::MAX;
                                    for i in 0..=ed.buffer.len() {
                                        let w = d2d.measure_singleline_width(&ed.buffer[..i], 11.0, true);
                                        let d = (rel - w).abs();
                                        if d < best_dist {
                                            best_dist = d;
                                            best_idx = i;
                                        }
                                    }
                                    ed.cursor_idx = best_idx;
                                }
                                state.toolbar.hex_caret_visible = true;
                            }
                            state.render();
                            return LRESULT(0);
                        }
                        PopupAction::CopyHex => {
                            state.copy_active_hex_to_clipboard(true);
                            state.render();
                            return LRESULT(0);
                        }
                        PopupAction::Eyedropper => {
                            state.previous_tool_before_pipette = if state.toolbar.active_tool != ToolMode::Pipette {
                                state.toolbar.active_tool
                            } else {
                                ToolMode::Freehand
                            };
                            state.toolbar.dismiss_popup();
                            state.pipette_buffer = Some(state.capture_rendered_canvas());
                            state.toolbar.active_tool = ToolMode::Pipette;
                            state.show_toast(state.toolbar.language.toast_pipette_prompt());
                            state.render();
                            return LRESULT(0);
                        }
                        PopupAction::SelectOpacity(op) => {
                            state.toolbar.opacity = op;
                            let pct = (op * 100.0).round() as i32;
                            state.show_toast(&state.toolbar.language.toast_opacity(pct));
                        }
                        PopupAction::SelectThickness(th) => {
                            state.toolbar.thickness = th;
                            if let Some(ed) = &mut state.text_editor {
                                ed.font_size = th * 3.5 + 14.0;
                            }
                            state.show_toast(&state.toolbar.language.toast_stroke_size(th));
                        }
                        PopupAction::AdjustThickness(delta) => {
                            state.toolbar.thickness = (state.toolbar.thickness + delta).clamp(1.0, 32.0);
                            if let Some(ed) = &mut state.text_editor {
                                ed.font_size = state.toolbar.thickness * 3.5 + 14.0;
                            }
                            state.show_toast(&state.toolbar.language.toast_stroke_size(state.toolbar.thickness));
                        }
                        PopupAction::SelectCanvasMode(mode) => {
                            state.toolbar.canvas_mode = mode;
                            state.show_toast(mode.label(state.toolbar.language));
                            state.toolbar.dismiss_popup();
                        }
                        PopupAction::SaveMonitorPng(idx) => {
                            state.toolbar.dismiss_popup();
                            state.export_display_action(idx, "png");
                        }
                        PopupAction::SaveMonitorPdf(idx) => {
                            state.toolbar.dismiss_popup();
                            state.export_display_action(idx, "pdf");
                        }
                        PopupAction::CopyMonitorClipboard(idx) => {
                            state.toolbar.dismiss_popup();
                            state.export_display_action(idx, "clipboard");
                        }
                    }
                    state.render();
                    return LRESULT(0);
                }

                HitTestResult::Miss => {}
            }

            // Clicking outside an active Text Box commits & closes editing
            if state.text_editor.is_some() {
                state.commit_text_if_any();
                state.render();
                return LRESULT(0);
            }

            // Check if this click completes a pending double-click on a committed Text Box
            if let Some(pending) = state.pending_dblclick.take() {
                let dbl_ms = crate::settings::get_settings().double_click_ms.clamp(150, 700) as u128;
                let elapsed_ms = pending.down_time.elapsed().as_millis();
                let dist = ((mx - pending.pos.0).powi(2) + (my - pending.pos.1).powi(2)).sqrt();
                if elapsed_ms <= dbl_ms && dist <= 8.0 && pending.text_idx < state.history.actions.len() {
                    let _ = KillTimer(hwnd, TIMER_DBLCLICK_TEXT);
                    if state.history.actions.len() > pending.pre_click_action_len {
                        state.history.actions.truncate(pending.pre_click_action_len);
                    }
                    state.history.next_number = pending.pre_click_next_number;
                    if pending.created_bend_phase {
                        state.curve_phase = CurvePhase::Idle;
                    }
                    state.open_existing_text_box(pending.text_idx);
                    state.render();
                    return LRESULT(0);
                }
            }

            // Text Tool Click or Drag-to-Create Box
            if state.toolbar.active_tool == ToolMode::Text {
                state.is_creating_text_box = true;
                state.text_create_start = (mx, my);
                state.draw_current = (mx, my);
                SetCapture(hwnd);
                return LRESULT(0);
            }

            // Snip Tool Drag Start
            if state.toolbar.active_tool == ToolMode::Snip {
                state.is_snipping = true;
                state.snip_start = (mx, my);
                state.snip_rect = None;
                SetCapture(hwnd);
                state.render();
                return LRESULT(0);
            }

            // Standard / Arrow / NumberedArrow / Curve Drag Start
            state.pre_click_snapshot = Some((
                state.history.actions.len(),
                state.history.next_number,
                (mx, my),
            ));
            state.is_drawing = true;
            state.draw_start = (mx, my);
            state.draw_current = (mx, my);
            state.current_points.clear();
            state.current_points.push((mx, my));
            SetCapture(hwnd);

            LRESULT(0)
        }

        WM_LBUTTONUP => {
            let mx = (lparam.0 & 0xFFFF) as i16 as f32;
            let my = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;

            if state.is_dragging_hue || state.is_dragging_lightness {
                state.is_dragging_hue = false;
                state.is_dragging_lightness = false;
                let _ = ReleaseCapture();
                state.render();
                return LRESULT(0);
            }

            if state.is_dragging_toolbar {
                state.is_dragging_toolbar = false;
                let _ = ReleaseCapture();
                return LRESULT(0);
            }

            if state.text_drag_mode != TextDragMode::None {
                state.text_drag_mode = TextDragMode::None;
                let _ = ReleaseCapture();
                state.render();
                return LRESULT(0);
            }

            if state.is_creating_text_box {
                state.is_creating_text_box = false;
                let _ = ReleaseCapture();
                let dx = (mx - state.text_create_start.0).abs();
                let dy = (my - state.text_create_start.1).abs();
                if dx >= 14.0 || dy >= 14.0 {
                    let x = state.text_create_start.0.min(mx);
                    let y = state.text_create_start.1.min(my);
                    let w = dx.clamp(120.0, 1800.0);
                    state.open_new_text_box((x, y), w);
                } else if let Some(text_idx) = state.hit_text_index(mx, my) {
                    let dbl_ms = crate::settings::get_settings().double_click_ms.clamp(150, 700);
                    state.pending_dblclick = Some(PendingDoubleClick {
                        down_time: std::time::Instant::now(),
                        pos: (mx, my),
                        text_idx,
                        pre_click_action_len: state.history.actions.len(),
                        pre_click_next_number: state.history.next_number,
                        created_bend_phase: false,
                        deferred_new_text: true,
                    });
                    let _ = SetTimer(hwnd, TIMER_DBLCLICK_TEXT, dbl_ms, None);
                } else {
                    state.open_new_text_box((mx, my), 360.0);
                }
                state.render();
                return LRESULT(0);
            }

            if state.is_snipping {
                state.is_snipping = false;
                let _ = ReleaseCapture();
                let l = state.snip_start.0.min(mx);
                let t = state.snip_start.1.min(my);
                let r = state.snip_start.0.max(mx);
                let b = state.snip_start.1.max(my);
                if (r - l) > 10.0 && (b - t) > 10.0 {
                    state.snip_rect = Some((l, t, r, b));
                }
                state.render();
                return LRESULT(0);
            }

            if state.is_drawing {
                state.is_drawing = false;
                let _ = ReleaseCapture();

                let col = state.toolbar.color;
                let th = state.toolbar.thickness;
                let op = state.toolbar.opacity;
                let mut created_bend_phase = false;
                let dx = mx - state.draw_start.0;
                let dy = my - state.draw_start.1;
                let drag_dist = (dx * dx + dy * dy).sqrt();

                match state.toolbar.active_tool {
                    ToolMode::Freehand => {
                        if !state.current_points.is_empty() {
                            state.history.push(DrawAction::Freehand {
                                points: state.current_points.clone(),
                                color: col,
                                thickness: th,
                                opacity: op,
                            });
                        }
                    }
                    ToolMode::Line => {
                        if drag_dist >= 3.0 {
                            state.history.push(DrawAction::Line {
                                start: state.draw_start,
                                end: (mx, my),
                                color: col,
                                thickness: th,
                                opacity: op,
                            });
                        }
                    }
                    ToolMode::Rectangle => {
                        if drag_dist >= 3.0 {
                            state.history.push(DrawAction::Rectangle {
                                start: state.draw_start,
                                end: (mx, my),
                                color: col,
                                thickness: th,
                                opacity: op,
                                fill: false,
                            });
                        }
                    }
                    ToolMode::FilledRectangle => {
                        if drag_dist >= 3.0 {
                            state.history.push(DrawAction::Rectangle {
                                start: state.draw_start,
                                end: (mx, my),
                                color: col,
                                thickness: th,
                                opacity: op,
                                fill: true,
                            });
                        }
                    }
                    ToolMode::Circle => {
                        if drag_dist >= 3.0 {
                            state.history.push(DrawAction::Circle {
                                start: state.draw_start,
                                end: (mx, my),
                                color: col,
                                thickness: th,
                                opacity: op,
                            });
                        }
                    }
                    ToolMode::Arrow => {
                        if drag_dist >= 3.0 {
                            state.history.push(DrawAction::Arrow {
                                start: state.draw_start,
                                end: (mx, my),
                                color: col,
                                thickness: th,
                                opacity: op,
                            });
                        }
                    }
                    ToolMode::NumberedBadge => {
                        // NUMBERED ARROW COMMIT
                        if drag_dist >= 3.0 {
                            state.history.push(DrawAction::NumberedArrow {
                                start: state.draw_start,
                                end: (mx, my),
                                number: state.history.next_number,
                                color: col,
                                thickness: th,
                                opacity: op,
                            });
                        }
                    }
                    ToolMode::Curve => {
                        if drag_dist > 5.0 {
                            state.curve_phase = CurvePhase::Bending {
                                start: state.draw_start,
                                end: (mx, my),
                            };
                            created_bend_phase = true;
                            state.show_toast(state.toolbar.language.toast_curve_bending());
                        }
                    }
                    ToolMode::Blur => {
                        if drag_dist >= 3.0 {
                            state.history.push(DrawAction::Blur {
                                start: state.draw_start,
                                end: (mx, my),
                                intensity: state.blur_intensity,
                            });
                        }
                    }
                    _ => {}
                }

                // Arm pending double-click candidate if user made a stationary click over an existing text box
                if let Some((pre_len, pre_next_num, down_pos)) = state.pre_click_snapshot.take() {
                    let tap_dist = ((mx - down_pos.0).powi(2) + (my - down_pos.1).powi(2)).sqrt();
                    if tap_dist <= 6.0 {
                        if let Some(text_idx) = state.hit_text_index(mx, my) {
                            let dbl_ms = crate::settings::get_settings().double_click_ms.clamp(150, 700);
                            state.pending_dblclick = Some(PendingDoubleClick {
                                down_time: std::time::Instant::now(),
                                pos: (mx, my),
                                text_idx,
                                pre_click_action_len: pre_len,
                                pre_click_next_number: pre_next_num,
                                created_bend_phase,
                                deferred_new_text: false,
                            });
                            let _ = SetTimer(hwnd, TIMER_DBLCLICK_TEXT, dbl_ms, None);
                        }
                    }
                }

                state.maybe_restore_spring_tool();

                state.render();
            }

            LRESULT(0)
        }

        WM_RBUTTONDOWN => {
            let _ = SetFocus(hwnd);
            if state.is_drawing {
                state.is_drawing = false;
                state.current_points.clear();
                let _ = ReleaseCapture();
                state.maybe_restore_spring_tool();
                state.render();
                return LRESULT(0);
            }
            handle_escape_press(state);
            LRESULT(0)
        }

        WM_CHAR => {
            if state.toolbar.hex_editor.is_some() {
                let ctrl_down = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
                let ch = char::from_u32(wparam.0 as u32).unwrap_or('\0');
                if ch == '\x1b' || ch == '\r' || ch == '\n' {
                    return LRESULT(0);
                }
                if ch == '\x08' {
                    if let Some(ed) = &mut state.toolbar.hex_editor {
                        if ed.select_all {
                            ed.buffer.clear();
                            ed.cursor_idx = 0;
                            ed.select_all = false;
                        } else if ed.cursor_idx > 0 && ed.cursor_idx <= ed.buffer.len() {
                            ed.cursor_idx -= 1;
                            ed.buffer.remove(ed.cursor_idx);
                        }
                        state.toolbar.hex_caret_visible = true;
                    }
                    state.sync_color_from_hex_editor();
                    state.render();
                    return LRESULT(0);
                }
                if !ctrl_down && (ch == '#' || ch.is_ascii_hexdigit()) {
                    let ins = ch.to_ascii_uppercase();
                    if let Some(ed) = &mut state.toolbar.hex_editor {
                        if ed.select_all {
                            ed.buffer.clear();
                            ed.cursor_idx = 0;
                            ed.select_all = false;
                        }
                        if ins == '#' {
                            if !ed.buffer.starts_with('#') && ed.cursor_idx == 0 && ed.buffer.len() < 7 {
                                ed.buffer.insert(0, '#');
                                ed.cursor_idx = 1;
                            }
                        } else {
                            let max_len = if ed.buffer.starts_with('#') { 7 } else { 6 };
                            if ed.buffer.len() < max_len {
                                ed.buffer.insert(ed.cursor_idx, ins);
                                ed.cursor_idx += 1;
                            }
                        }
                        state.toolbar.hex_caret_visible = true;
                    }
                    state.sync_color_from_hex_editor();
                    state.render();
                }
                return LRESULT(0);
            }

            if state.text_editor.is_some() {
                let ctrl_down = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
                let ch = char::from_u32(wparam.0 as u32).unwrap_or('\0');
                if ch == '\x1b' {
                    // Esc handled via WM_KEYDOWN / WM_HOTKEY
                    return LRESULT(0);
                }
                if ch == '\r' || (ch == '\n' && !ctrl_down) {
                    if let Some(ed) = &mut state.text_editor {
                        if ed.select_all {
                            ed.text.clear();
                            ed.cursor_idx = 0;
                            ed.select_all = false;
                        }
                        ed.text.insert(ed.cursor_idx, '\n');
                        ed.cursor_idx += 1;
                        state.text_cursor_visible = true;
                    }
                } else if ch == '\x08' {
                    if let Some(ed) = &mut state.text_editor {
                        if ed.select_all {
                            ed.text.clear();
                            ed.cursor_idx = 0;
                            ed.select_all = false;
                        } else if ed.cursor_idx > 0 {
                            let prev = ed.text[..ed.cursor_idx]
                                .char_indices()
                                .last()
                                .map(|(idx, _)| idx)
                                .unwrap_or(0);
                            ed.text.remove(prev);
                            ed.cursor_idx = prev;
                        }
                        state.text_cursor_visible = true;
                    }
                } else if !ctrl_down && !ch.is_control() {
                    if let Some(ed) = &mut state.text_editor {
                        if ed.select_all {
                            ed.text.clear();
                            ed.cursor_idx = 0;
                            ed.select_all = false;
                        }
                        ed.text.insert(ed.cursor_idx, ch);
                        ed.cursor_idx += ch.len_utf8();
                        state.text_cursor_visible = true;
                    }
                }
                state.render();
                return LRESULT(0);
            }
            LRESULT(0)
        }

        WM_KEYDOWN => {
            let key = wparam.0 as u32;
            let ctrl_down = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
            let shift_down = (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
            let alt_down = (GetKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0;
            let is_repeat = (lparam.0 & (1 << 30)) != 0;

            if key == VK_ESCAPE.0 as u32 {
                handle_escape_press(state);
                return LRESULT(0);
            }

            if key == VK_F1.0 as u32 {
                crate::dialog::show_dialog(ActiveModal::Help);
                return LRESULT(0);
            }

            // Settings modal key handling
            if state.active_modal == ActiveModal::Settings {
                if let Some(tool) = state.rebinding_tool {
                    if key == VK_ESCAPE.0 as u32 {
                        state.rebinding_tool = None;
                        state.render();
                        return LRESULT(0);
                    }
                    if (key >= 0x41 && key <= 0x5A) || (key >= 0x30 && key <= 0x39) {
                        let ch = (key as u8) as char;
                        state.temp_settings.keybindings.set_key(tool, ch);
                        let tool_name = tool.label(state.temp_settings.language);
                        state.show_toast(&state.temp_settings.language.toast_kb_rebound(ch, tool_name));
                        state.rebinding_tool = None;
                        state.render();
                        return LRESULT(0);
                    }
                    return LRESULT(0);
                }

                // Enter key saves in Settings modal
                if key == 0x0D /* VK_RETURN */ {
                    crate::settings::save_settings(&state.temp_settings);
                    state.toolbar.language = state.temp_settings.language;
                    state.show_toast(state.temp_settings.language.toast_settings_saved());
                    state.active_modal = ActiveModal::None;
                    state.hovered_modal_btn = None;
                    state.render();
                    return LRESULT(0);
                }
            }

            // If any modal is active, suppress tool switching shortcuts
            if state.active_modal != ActiveModal::None {
                return LRESULT(0);
            }

            // If user is currently editing the ColorPicker hex input, handle navigation, Copy/Paste/All, Enter/Tab
            if state.toolbar.hex_editor.is_some() {
                if key == VK_RETURN.0 as u32 || key == VK_TAB.0 as u32 {
                    state.finish_hex_editor_commit();
                    state.render();
                    return LRESULT(0);
                }
                if ctrl_down && key == 'A' as u32 {
                    if let Some(ed) = &mut state.toolbar.hex_editor {
                        ed.select_all = !ed.buffer.is_empty();
                        ed.cursor_idx = ed.buffer.len();
                        state.toolbar.hex_caret_visible = true;
                    }
                    state.render();
                    return LRESULT(0);
                }
                if ctrl_down && key == 'C' as u32 {
                    state.copy_active_hex_to_clipboard(false);
                    state.render();
                    return LRESULT(0);
                }
                if ctrl_down && key == 'V' as u32 {
                    if let Some(pasted) = read_text_from_clipboard(hwnd) {
                        if let Some((r, g, b)) = crate::utils::parse_hex_color_flexible(&pasted) {
                            let normalized = format!("#{:02X}{:02X}{:02X}", r, g, b);
                            if let Some(ed) = &mut state.toolbar.hex_editor {
                                ed.cursor_idx = normalized.len();
                                ed.buffer = normalized;
                                ed.select_all = false;
                                state.toolbar.hex_caret_visible = true;
                            }
                        } else if let Some(ed) = &mut state.toolbar.hex_editor {
                            if ed.select_all {
                                ed.buffer.clear();
                                ed.cursor_idx = 0;
                                ed.select_all = false;
                            }
                            for c in pasted.trim().chars() {
                                let uc = c.to_ascii_uppercase();
                                if uc == '#' && !ed.buffer.starts_with('#') && ed.cursor_idx == 0 && ed.buffer.len() < 7 {
                                    ed.buffer.insert(0, '#');
                                    ed.cursor_idx = 1;
                                } else if uc.is_ascii_hexdigit() {
                                    let max_len = if ed.buffer.starts_with('#') { 7 } else { 6 };
                                    if ed.buffer.len() < max_len {
                                        ed.buffer.insert(ed.cursor_idx, uc);
                                        ed.cursor_idx += 1;
                                    }
                                }
                            }
                            state.toolbar.hex_caret_visible = true;
                        }
                        state.sync_color_from_hex_editor();
                        state.render();
                    }
                    return LRESULT(0);
                }
                if key == VK_LEFT.0 as u32 {
                    if let Some(ed) = &mut state.toolbar.hex_editor {
                        ed.select_all = false;
                        if ed.cursor_idx > 0 {
                            ed.cursor_idx -= 1;
                        }
                        state.toolbar.hex_caret_visible = true;
                    }
                    state.render();
                    return LRESULT(0);
                }
                if key == VK_RIGHT.0 as u32 {
                    if let Some(ed) = &mut state.toolbar.hex_editor {
                        ed.select_all = false;
                        if ed.cursor_idx < ed.buffer.len() {
                            ed.cursor_idx += 1;
                        }
                        state.toolbar.hex_caret_visible = true;
                    }
                    state.render();
                    return LRESULT(0);
                }
                if key == VK_HOME.0 as u32 {
                    if let Some(ed) = &mut state.toolbar.hex_editor {
                        ed.select_all = false;
                        ed.cursor_idx = 0;
                        state.toolbar.hex_caret_visible = true;
                    }
                    state.render();
                    return LRESULT(0);
                }
                if key == VK_END.0 as u32 {
                    if let Some(ed) = &mut state.toolbar.hex_editor {
                        ed.select_all = false;
                        ed.cursor_idx = ed.buffer.len();
                        state.toolbar.hex_caret_visible = true;
                    }
                    state.render();
                    return LRESULT(0);
                }
                if key == VK_DELETE.0 as u32 {
                    if let Some(ed) = &mut state.toolbar.hex_editor {
                        if ed.select_all {
                            ed.buffer.clear();
                            ed.cursor_idx = 0;
                            ed.select_all = false;
                        } else if ed.cursor_idx < ed.buffer.len() {
                            ed.buffer.remove(ed.cursor_idx);
                        }
                        state.toolbar.hex_caret_visible = true;
                    }
                    state.sync_color_from_hex_editor();
                    state.render();
                    return LRESULT(0);
                }
                return LRESULT(0);
            }

            // If user is currently editing a text box, handle navigation, Ctrl+Enter, Ctrl+V, Ctrl+A, Delete
            if state.text_editor.is_some() {
                if ctrl_down && key == VK_RETURN.0 as u32 {
                    state.commit_text_if_any();
                    state.render();
                    return LRESULT(0);
                }
                if ctrl_down && key == 'A' as u32 {
                    if let Some(ed) = &mut state.text_editor {
                        ed.select_all = !ed.text.is_empty();
                        ed.cursor_idx = ed.text.len();
                        state.text_cursor_visible = true;
                    }
                    state.render();
                    return LRESULT(0);
                }
                if ctrl_down && key == 'C' as u32 {
                    if let Some(ed) = &state.text_editor {
                        if !ed.text.is_empty() {
                            copy_text_to_clipboard(hwnd, &ed.text);
                        }
                    }
                    return LRESULT(0);
                }
                if ctrl_down && key == 'V' as u32 {
                    if let Some(pasted) = read_text_from_clipboard(hwnd) {
                        if let Some(ed) = &mut state.text_editor {
                            if ed.select_all {
                                ed.text.clear();
                                ed.cursor_idx = 0;
                                ed.select_all = false;
                            }
                            ed.text.insert_str(ed.cursor_idx, &pasted);
                            ed.cursor_idx += pasted.len();
                            state.text_cursor_visible = true;
                        }
                        state.render();
                    }
                    return LRESULT(0);
                }
                if key == VK_LEFT.0 as u32 {
                    if let Some(ed) = &mut state.text_editor {
                        ed.select_all = false;
                        if ed.cursor_idx > 0 {
                            ed.cursor_idx = ed.text[..ed.cursor_idx]
                                .char_indices()
                                .last()
                                .map(|(idx, _)| idx)
                                .unwrap_or(0);
                        }
                        state.text_cursor_visible = true;
                    }
                    state.render();
                    return LRESULT(0);
                }
                if key == VK_RIGHT.0 as u32 {
                    if let Some(ed) = &mut state.text_editor {
                        ed.select_all = false;
                        if ed.cursor_idx < ed.text.len() {
                            if let Some(ch) = ed.text[ed.cursor_idx..].chars().next() {
                                ed.cursor_idx += ch.len_utf8();
                            }
                        }
                        state.text_cursor_visible = true;
                    }
                    state.render();
                    return LRESULT(0);
                }
                if key == VK_UP.0 as u32 {
                    if let (Some(d2d), Some(ed)) = (&state.d2d, &mut state.text_editor) {
                        ed.select_all = false;
                        ed.cursor_idx = d2d.move_caret_vertical_in_text_box(
                            &ed.text,
                            ed.width,
                            ed.font_size,
                            ed.cursor_idx,
                            -1,
                        );
                        state.text_cursor_visible = true;
                    }
                    state.render();
                    return LRESULT(0);
                }
                if key == VK_DOWN.0 as u32 {
                    if let (Some(d2d), Some(ed)) = (&state.d2d, &mut state.text_editor) {
                        ed.select_all = false;
                        ed.cursor_idx = d2d.move_caret_vertical_in_text_box(
                            &ed.text,
                            ed.width,
                            ed.font_size,
                            ed.cursor_idx,
                            1,
                        );
                        state.text_cursor_visible = true;
                    }
                    state.render();
                    return LRESULT(0);
                }
                if key == VK_HOME.0 as u32 {
                    if let Some(ed) = &mut state.text_editor {
                        ed.select_all = false;
                        if ctrl_down {
                            ed.cursor_idx = 0;
                        } else {
                            ed.cursor_idx = ed.text[..ed.cursor_idx]
                                .rfind('\n')
                                .map(|p| p + 1)
                                .unwrap_or(0);
                        }
                        state.text_cursor_visible = true;
                    }
                    state.render();
                    return LRESULT(0);
                }
                if key == VK_END.0 as u32 {
                    if let Some(ed) = &mut state.text_editor {
                        ed.select_all = false;
                        if ctrl_down {
                            ed.cursor_idx = ed.text.len();
                        } else {
                            ed.cursor_idx = ed.text[ed.cursor_idx..]
                                .find('\n')
                                .map(|p| ed.cursor_idx + p)
                                .unwrap_or(ed.text.len());
                        }
                        state.text_cursor_visible = true;
                    }
                    state.render();
                    return LRESULT(0);
                }
                if key == VK_DELETE.0 as u32 {
                    if let Some(ed) = &mut state.text_editor {
                        if ed.select_all {
                            ed.text.clear();
                            ed.cursor_idx = 0;
                            ed.select_all = false;
                        } else if ed.cursor_idx < ed.text.len() {
                            ed.text.remove(ed.cursor_idx);
                        }
                        state.text_cursor_visible = true;
                    }
                    state.render();
                    return LRESULT(0);
                }
                return LRESULT(0);
            }

            if key == VK_DELETE.0 as u32 {
                let _ = KillTimer(hwnd, TIMER_TEXT_CARET);
                let _ = KillTimer(hwnd, TIMER_DBLCLICK_TEXT);
                state.history.clear();
                state.history.reset_counter();
                state.text_editor = None;
                state.pending_dblclick = None;
                state.snip_rect = None;
                state.curve_phase = CurvePhase::Idle;
                state.show_toast(state.toolbar.language.toast_clear());
                state.render();
                return LRESULT(0);
            }

            // Ctrl combinations (Undo, Redo, Copy, Save)
            if ctrl_down {
                if key == 'Z' as u32 {
                    state.ctrl_used_for_shortcut = true;
                    state.history.undo();
                    state.show_toast(state.toolbar.language.toast_undo());
                    if state.active_spring_tool == Some(ToolMode::Arrow) || state.active_spring_tool == Some(ToolMode::NumberedBadge) {
                        state.toolbar.active_tool = state.base_tool;
                        state.active_spring_tool = None;
                    }
                    state.render();
                    return LRESULT(0);
                }
                if key == 'Y' as u32 {
                    state.ctrl_used_for_shortcut = true;
                    state.history.redo();
                    state.show_toast(state.toolbar.language.toast_redo());
                    if state.active_spring_tool == Some(ToolMode::Arrow) || state.active_spring_tool == Some(ToolMode::NumberedBadge) {
                        state.toolbar.active_tool = state.base_tool;
                        state.active_spring_tool = None;
                    }
                    state.render();
                    return LRESULT(0);
                }
                if key == 'C' as u32 {
                    state.ctrl_used_for_shortcut = true;
                    if let Some(r) = state.snip_rect {
                        let full_bgra = state.capture_rendered_canvas();
                        let full_w = state.capture.width;
                        let full_h = state.capture.height;
                        let x1 = r.0.min(r.2);
                        let x2 = r.0.max(r.2);
                        let y1 = r.1.min(r.3);
                        let y2 = r.1.max(r.3);
                        let cx = x1.round().clamp(0.0, (full_w.saturating_sub(1)) as f32) as u32;
                        let cy = y1.round().clamp(0.0, (full_h.saturating_sub(1)) as f32) as u32;
                        let cw = (x2 - x1).round().clamp(1.0, (full_w.saturating_sub(cx)) as f32) as u32;
                        let ch = (y2 - y1).round().clamp(1.0, (full_h.saturating_sub(cy)) as f32) as u32;
                        let cropped = crop_bgra(
                            &full_bgra,
                            full_w,
                            full_h,
                            cx,
                            cy,
                            cw,
                            ch,
                        );
                        if copy_bgra_to_clipboard(hwnd, cw, ch, &cropped) {
                            state.show_toast(state.toolbar.language.toast_snip_copied());
                            state.reset_after_snip();
                            hide_overlay(state);
                        }
                    } else {
                        state.export_display_action(0, "clipboard");
                    }
                    if state.active_spring_tool == Some(ToolMode::Arrow) || state.active_spring_tool == Some(ToolMode::NumberedBadge) {
                        state.toolbar.active_tool = state.base_tool;
                        state.active_spring_tool = None;
                    }
                    return LRESULT(0);
                }
                if key == 'S' as u32 {
                    state.ctrl_used_for_shortcut = true;
                    state.export_display_action(0, "png");
                    if state.active_spring_tool == Some(ToolMode::Arrow) || state.active_spring_tool == Some(ToolMode::NumberedBadge) {
                        state.toolbar.active_tool = state.base_tool;
                        state.active_spring_tool = None;
                    }
                    return LRESULT(0);
                }
            }

            // AltGr sends Ctrl + Alt (VK_RMENU); cancel any spring Arrow triggered by the leading Ctrl event
            if key == VK_MENU.0 as u32 {
                if state.active_spring_tool == Some(ToolMode::Arrow) && !state.is_drawing {
                    state.toolbar.active_tool = state.base_tool;
                    state.active_spring_tool = None;
                    state.render();
                }
                return LRESULT(0);
            }

            // Spring-Loaded Modifier Keys:
            // Shift = Line
            // Ctrl = Arrow (ignore AltGr's synthetic Ctrl+RMENU)
            // Ctrl + Shift = Numbered Badge
            if key == VK_CONTROL.0 as u32 {
                if alt_down || is_phys_down(VK_RMENU.0 as i32) {
                    return LRESULT(0);
                }
                if !is_repeat {
                    state.ctrl_used_for_shortcut = false;
                    let target = if shift_down {
                        ToolMode::NumberedBadge
                    } else {
                        ToolMode::Arrow
                    };
                    if state.active_spring_tool != Some(target) {
                        state.active_spring_tool = Some(target);
                        state.toolbar.active_tool = target;
                        state.render();
                    }
                }
                return LRESULT(0);
            }

            if key == VK_SHIFT.0 as u32 {
                if !is_repeat {
                    let target = if ctrl_down && !alt_down && !is_phys_down(VK_RMENU.0 as i32) {
                        ToolMode::NumberedBadge
                    } else {
                        ToolMode::Line
                    };
                    if state.active_spring_tool != Some(target) {
                        state.active_spring_tool = Some(target);
                        state.toolbar.active_tool = target;
                        state.render();
                    }
                }
                return LRESULT(0);
            }

            // In-app Tool Shortcuts (Hybrid: Hold to spring-switch / Tap to lock)
            if !ctrl_down && !alt_down {
                if (key >= 0x41 && key <= 0x5A) || (key >= 0x30 && key <= 0x39) {
                    let ch = (key as u8) as char;
                    let s = crate::settings::get_settings();
                    if let Some(tool) = s.keybindings.get_tool(ch) {
                        if tool == ToolMode::Pipette {
                            if !is_repeat {
                                state.previous_tool_before_pipette = if state.toolbar.active_tool != ToolMode::Pipette {
                                    state.toolbar.active_tool
                                } else {
                                    state.base_tool
                                };
                                state.toolbar.dismiss_popup();
                                state.pipette_buffer = Some(state.capture_rendered_canvas());
                                state.toolbar.active_tool = ToolMode::Pipette;
                                state.show_toast(state.toolbar.language.toast_pipette_prompt());
                                state.render();
                            }
                            return LRESULT(0);
                        }

                        if !is_repeat {
                            if state.held_tool_keys.iter().all(|(k, _, _)| *k != key) {
                                state.held_tool_keys.push((key, tool, std::time::Instant::now()));
                            }
                            state.active_spring_tool = Some(tool);
                            state.toolbar.active_tool = tool;
                            state.on_tool_switched(tool);
                            state.render();
                        }
                        return LRESULT(0);
                    }
                }
            }

            LRESULT(0)
        }

        WM_KEYUP => {
            let key = wparam.0 as u32;

            // Prune dead physical keys, but keep `key` intact below if editing isn't active so we can process its tap/hold duration
            state.held_tool_keys.retain(|(k, _, _)| *k == key || is_phys_down(*k as i32));

            if state.toolbar.hex_editor.is_some() || state.text_editor.is_some() {
                state.held_tool_keys.retain(|(k, _, _)| *k != key);
                return LRESULT(0);
            }

            // Check hybrid tool keys release
            if let Some(idx) = state.held_tool_keys.iter().position(|(k, _, _)| *k == key) {
                let (_, tool, press_time) = state.held_tool_keys.remove(idx);
                let duration = press_time.elapsed();

                if let Some(&(_, next_tool, _)) = state.held_tool_keys.last() {
                    if !state.is_drawing {
                        state.active_spring_tool = Some(next_tool);
                        state.toolbar.active_tool = next_tool;
                        state.on_tool_switched(next_tool);
                        state.render();
                    }
                } else if duration.as_millis() < 280 && !state.is_drawing {
                    // Quick TAP: Permanently switch tool!
                    state.base_tool = tool;
                    state.toolbar.active_tool = tool;
                    state.active_spring_tool = None;
                    state.on_tool_switched(tool);
                    state.show_toast(tool.label(state.toolbar.language));
                    state.render();
                } else if !state.is_drawing {
                    // HOLD: Spring-loaded release
                    state.toolbar.active_tool = state.base_tool;
                    state.active_spring_tool = None;
                    state.on_tool_switched(state.base_tool);
                    state.render();
                }
                return LRESULT(0);
            }

            // Check modifier keys release using live physical state
            let ctrl_down = is_phys_down(VK_CONTROL.0 as i32) && !is_phys_down(VK_RMENU.0 as i32);
            let shift_down = is_phys_down(VK_SHIFT.0 as i32);

            if key == VK_CONTROL.0 as u32 || key == VK_SHIFT.0 as u32 {
                if !ctrl_down && !shift_down {
                    if let Some(st) = state.active_spring_tool {
                        if matches!(st, ToolMode::Line | ToolMode::Arrow | ToolMode::NumberedBadge) {
                            if !state.is_drawing {
                                state.toolbar.active_tool = state.base_tool;
                                state.active_spring_tool = None;
                                state.render();
                            }
                        }
                    }
                } else if ctrl_down && !shift_down {
                    if state.active_spring_tool == Some(ToolMode::NumberedBadge) {
                        if !state.is_drawing {
                            state.active_spring_tool = Some(ToolMode::Arrow);
                            state.toolbar.active_tool = ToolMode::Arrow;
                            state.render();
                        }
                    }
                } else if !ctrl_down && shift_down {
                    if state.active_spring_tool == Some(ToolMode::NumberedBadge) {
                        if !state.is_drawing {
                            state.active_spring_tool = Some(ToolMode::Line);
                            state.toolbar.active_tool = ToolMode::Line;
                            state.render();
                        }
                    }
                }
                return LRESULT(0);
            }

            LRESULT(0)
        }

        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }

        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub fn create_overlay_window() -> Option<HWND> {
    unsafe {
        let class_name = w!("DrawItOverlayClass");
        let h_module = windows::Win32::System::LibraryLoader::GetModuleHandleW(None).ok()?;
        let h_instance = windows::Win32::Foundation::HINSTANCE(h_module.0);

        // Load embedded application icon (resource ID 1)
        let ico_big = LoadImageW(
            h_instance,
            PCWSTR(1 as *const u16),
            IMAGE_ICON,
            GetSystemMetrics(SM_CXICON),
            GetSystemMetrics(SM_CYICON),
            LR_DEFAULTCOLOR | LR_SHARED,
        )
        .ok()
        .map(|h| HICON(h.0))
        .unwrap_or(HICON(ptr::null_mut()));

        let ico_sm = LoadImageW(
            h_instance,
            PCWSTR(1 as *const u16),
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            LR_DEFAULTCOLOR | LR_SHARED,
        )
        .ok()
        .map(|h| HICON(h.0))
        .unwrap_or(HICON(ptr::null_mut()));

        let wnd_class = WNDCLASSEXW {
            cbSize: mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(overlay_wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: h_instance,
            hIcon: ico_big,
            hCursor: HCURSOR(ptr::null_mut()),
            hbrBackground: windows::Win32::Graphics::Gdi::HBRUSH(ptr::null_mut()),
            lpszMenuName: PCWSTR::null(),
            lpszClassName: class_name,
            hIconSm: ico_sm,
        };

        let _ = RegisterClassExW(&wnd_class);

        let initial_capture = capture_screen();

        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            class_name,
            w!("DrawIt"),
            WS_POPUP,
            initial_capture.left,
            initial_capture.top,
            initial_capture.width as i32,
            initial_capture.height as i32,
            None,
            None,
            h_instance,
            None,
        ).ok()?;

        let _ = SendMessageW(hwnd, WM_SETICON, WPARAM(1), LPARAM(ico_big.0 as isize));
        let _ = SendMessageW(hwnd, WM_SETICON, WPARAM(0), LPARAM(ico_sm.0 as isize));

        let mut state = Box::new(OverlayState::new(hwnd, initial_capture));

        if let Ok(d2d) = D2DContext::new(hwnd, state.capture.width, state.capture.height) {
            state.d2d = Some(d2d);
        }

        let state_ptr = Box::into_raw(state);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);

        Some(hwnd)
    }
}

pub fn show_overlay(hwnd: HWND) {
    unsafe {
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut OverlayState;
        if !ptr.is_null() {
            let state = &mut *ptr;

            // Refresh screen capture & displays
            state.refresh_screen_capture();

            // Reposition window over the entire virtual desktop
            let _ = SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                state.capture.left,
                state.capture.top,
                state.capture.width as i32,
                state.capture.height as i32,
                windows::Win32::UI::WindowsAndMessaging::SET_WINDOW_POS_FLAGS(0),
            );

            if let Some(d2d) = &mut state.d2d {
                d2d.resize(state.capture.width, state.capture.height);
            }

            // Fresh canvas on open: clear all drawings and reset numbering to 1
            let _ = KillTimer(hwnd, TIMER_TEXT_CARET);
            let _ = KillTimer(hwnd, TIMER_DBLCLICK_TEXT);
            state.history.clear();
            state.history.reset_counter();
            state.curve_phase = CurvePhase::Idle;
            state.text_editor = None;
            state.text_drag_mode = TextDragMode::None;
            state.is_creating_text_box = false;
            state.pending_dblclick = None;
            state.pre_click_snapshot = None;
            state.snip_rect = None;
            state.toast_message = None;

            // INTELLIGENT MULTI-MONITOR CENTERING:
            // Find which monitor the mouse cursor is currently on!
            let mut cursor_pt = POINT { x: 0, y: 0 };
            let _ = GetCursorPos(&mut cursor_pt);
            state.draw_current = ((cursor_pt.x - state.capture.left) as f32, (cursor_pt.y - state.capture.top) as f32);

            let active_mon = state.capture.monitors.iter().find(|m| {
                cursor_pt.x >= m.x && cursor_pt.x < m.x + m.width &&
                cursor_pt.y >= m.y && cursor_pt.y < m.y + m.height
            }).or_else(|| state.capture.monitors.first());

            if let Some(mon) = active_mon {
                let mon_client_x = (mon.x - state.capture.left) as f32;
                let mon_client_y = (mon.y - state.capture.top) as f32;
                let mon_w = mon.width as f32;

                state.toolbar.x = (mon_client_x + (mon_w - state.toolbar.width) / 2.0).max(mon_client_x + 10.0);
                state.toolbar.y = mon_client_y + 30.0;
            } else {
                let screen_w = state.capture.width as f32;
                state.toolbar.x = ((screen_w - state.toolbar.width) / 2.0).max(20.0);
                state.toolbar.y = 30.0;
            }

            state.toolbar.dismiss_popup();
            state.active_modal = ActiveModal::None;
            state.hovered_modal_btn = None;
            state.active_spring_tool = None;
            state.held_tool_keys.clear();
            state.ctrl_used_for_shortcut = false;
            if matches!(state.base_tool, ToolMode::Snip | ToolMode::Pipette) {
                state.base_tool = ToolMode::Freehand;
            }
            state.toolbar.active_tool = state.base_tool;
            if state.toolbar.active_tool == ToolMode::Blur {
                state.on_tool_switched(ToolMode::Blur);
            }

            let lang = crate::settings::get_settings().language;
            state.toolbar.language = lang;

            if let Some(update) = crate::updater::get_available_update() {
                state.show_toast(&lang.toast_update_available(&update.tag));
            }

            IS_OVERLAY_OPEN.store(true, Ordering::SeqCst);
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
            let _ = SetActiveWindow(hwnd);
            let _ = SetFocus(hwnd);
            let _ = UpdateWindow(hwnd);
            state.render();
        }
    }
}

pub fn hide_overlay(state: &mut OverlayState) {
    // Persist last used thickness and color into settings
    let mut curr_settings = crate::settings::load_settings();
    curr_settings.last_thickness = state.toolbar.thickness;
    curr_settings.last_color = state.toolbar.color;
    crate::settings::save_settings(&curr_settings);

    unsafe {
        let _ = KillTimer(state.hwnd, TIMER_TEXT_CARET);
        let _ = KillTimer(state.hwnd, TIMER_DBLCLICK_TEXT);
        let _ = KillTimer(state.hwnd, TIMER_HEX_COPIED);
        state.active_modal = ActiveModal::None;
        state.hovered_modal_btn = None;
        state.active_spring_tool = None;
        state.held_tool_keys.clear();
        state.ctrl_used_for_shortcut = false;
        state.toolbar.hex_editor = None;
        state.toolbar.hex_copied_until = None;
        state.toolbar.dismiss_popup();
        state.commit_text_if_any();
        state.history.clear();
        state.history.reset_counter();
        state.curve_phase = CurvePhase::Idle;
        state.text_editor = None;
        state.text_drag_mode = TextDragMode::None;
        state.is_creating_text_box = false;
        state.pending_dblclick = None;
        state.pre_click_snapshot = None;
        state.snip_rect = None;
        state.toast_message = None;
        state.pipette_buffer = None;
        state.is_dragging_hue = false;
        state.is_dragging_lightness = false;
        if state.toolbar.active_tool == ToolMode::Pipette {
            state.toolbar.active_tool = state.previous_tool_before_pipette;
        }
        IS_OVERLAY_OPEN.store(false, Ordering::SeqCst);
        let _ = ShowWindow(state.hwnd, SW_HIDE);
    }
}
