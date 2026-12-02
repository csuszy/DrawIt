use std::ptr;
use std::sync::Mutex;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, PAINTSTRUCT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetActiveWindow, SetCapture, SetFocus, VK_ESCAPE};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetCursorPos, GetSystemMetrics, GetWindowLongPtrW,
    GetWindowRect, LoadCursorW, LoadImageW, PostMessageW, RegisterClassExW, SetCursor,
    SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, ShowWindow, CS_DROPSHADOW, CS_HREDRAW,
    CS_VREDRAW, GWLP_USERDATA, HCURSOR, HICON, HWND_TOPMOST, IDC_ARROW, IDC_HAND, IMAGE_ICON,
    LR_DEFAULTCOLOR, LR_SHARED, SM_CXICON, SM_CXSMICON, SM_CYICON, SM_CYSMICON, SWP_SHOWWINDOW,
    SW_HIDE, SW_SHOW, WM_DESTROY, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_NCHITTEST, WM_PAINT, WM_SETCURSOR, WM_USER, WNDCLASSEXW, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};

use crate::d2d::D2DContext;
use crate::models::{ActiveModal, ToolKeybindings, ToolMode};
use crate::settings::{AppSettings, load_settings, save_settings};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ModalButton {
    Close,
    Action,
    Website,
}

const WM_SHOW_DIALOG: u32 = WM_USER + 201;

static GLOBAL_DIALOG_HWND: Mutex<Option<isize>> = Mutex::new(None);

pub struct DialogState {
    pub hwnd: HWND,
    pub d2d: Option<D2DContext>,
    pub modal: ActiveModal,
    pub width: f32,
    pub height: f32,
    pub temp_settings: AppSettings,
    pub settings_tab: usize,
    pub rebinding_tool: Option<ToolMode>,
    pub hovered_btn: Option<ModalButton>,
    pub is_dragging_dblclick_slider: bool,
    pub h_arrow: HCURSOR,
    pub h_hand: HCURSOR,
}

impl DialogState {
    pub fn new(hwnd: HWND) -> Self {
        let (h_arrow, h_hand) = unsafe {
            (
                LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                LoadCursorW(None, IDC_HAND).unwrap_or_default(),
            )
        };

        Self {
            hwnd,
            d2d: None,
            modal: ActiveModal::None,
            width: 480.0,
            height: 310.0,
            temp_settings: load_settings(),
            settings_tab: 0,
            rebinding_tool: None,
            hovered_btn: None,
            is_dragging_dblclick_slider: false,
            h_arrow,
            h_hand,
        }
    }

    pub fn open(&mut self, modal: ActiveModal) {
        self.modal = modal;
        self.temp_settings = load_settings();
        self.settings_tab = 0;
        self.rebinding_tool = None;
        self.hovered_btn = None;
        self.is_dragging_dblclick_slider = false;

        match modal {
            ActiveModal::About => {
                self.width = 460.0;
                self.height = 330.0;
            }
            ActiveModal::Help => {
                self.width = 680.0;
                self.height = 550.0;
            }
            ActiveModal::Settings => {
                self.width = 660.0;
                self.height = 708.0;
            }
            ActiveModal::None => {
                unsafe { let _ = ShowWindow(self.hwnd, SW_HIDE); }
                return;
            }
        }

        let w = self.width;
        let h = self.height;

        // Multi-monitor cursor centering
        let mut cursor_pt = POINT { x: 0, y: 0 };
        unsafe { let _ = GetCursorPos(&mut cursor_pt); }

        let monitors = crate::screen::get_all_monitors();
        let mon = monitors
            .iter()
            .find(|m| {
                cursor_pt.x >= m.x
                    && cursor_pt.x < m.x + m.width
                    && cursor_pt.y >= m.y
                    && cursor_pt.y < m.y + m.height
            })
            .or_else(|| monitors.first());

        let (cx, cy) = if let Some(m) = mon {
            (
                m.x + ((m.width - w as i32) / 2),
                m.y + ((m.height - h as i32) / 2),
            )
        } else {
            (200, 200)
        };

        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                cx,
                cy,
                w as i32,
                h as i32,
                SWP_SHOWWINDOW,
            );

            if let Some(d2d) = &mut self.d2d {
                d2d.resize(w as u32, h as u32);
            } else {
                self.d2d = D2DContext::new(self.hwnd, w as u32, h as u32).ok();
            }

            let _ = ShowWindow(self.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(self.hwnd);
            let _ = SetActiveWindow(self.hwnd);
            let _ = SetFocus(self.hwnd);
            self.render();
        }
    }

    pub fn close(&mut self) {
        self.modal = ActiveModal::None;
        self.rebinding_tool = None;
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    pub fn get_close_btn_rect(&self) -> (f32, f32, f32, f32) {
        (self.width - 38.0, 10.0, self.width - 10.0, 38.0)
    }

    pub fn get_act_btn_rect(&self) -> (f32, f32, f32, f32) {
        let w = self.width;
        let h = self.height;
        match self.modal {
            ActiveModal::About => ((w - 130.0) / 2.0, h - 42.0, (w + 130.0) / 2.0, h - 12.0),
            ActiveModal::Help => ((w - 130.0) / 2.0, h - 42.0, (w + 130.0) / 2.0, h - 12.0),
            ActiveModal::Settings => ((w - 180.0) / 2.0, h - 44.0, (w + 180.0) / 2.0, h - 12.0),
            ActiveModal::None => (0.0, 0.0, 0.0, 0.0),
        }
    }

    pub fn get_website_btn_rect(&self) -> (f32, f32, f32, f32) {
        if self.modal == ActiveModal::About {
            let mw = self.width;
            let bw = 270.0;
            let bx1 = (mw - bw) / 2.0;
            (bx1, 222.0, bx1 + bw, 252.0)
        } else {
            (0.0, 0.0, 0.0, 0.0)
        }
    }

    pub fn render(&mut self) {
        let d2d = match &self.d2d {
            Some(d) => d,
            None => return,
        };

        d2d.begin_draw();

        // 1. Dark glass background
        d2d.clear(0.10, 0.12, 0.16, 1.0);

        // 2. Subtle outer border
        d2d.draw_rounded_rectangle(
            0.5,
            0.5,
            self.width - 0.5,
            self.height - 0.5,
            12.0,
            (1.0, 1.0, 1.0, 0.18),
            1.2,
        );

        match self.modal {
            ActiveModal::About => self.render_about(d2d),
            ActiveModal::Help => self.render_help(d2d),
            ActiveModal::Settings => self.render_settings(d2d),
            ActiveModal::None => {}
        }

        let _ = d2d.end_draw();
    }

    fn render_about(&self, d2d: &D2DContext) {
        let mw = self.width;
        let _mh = self.height;
        let lang = self.temp_settings.language;
        let close = self.get_close_btn_rect();
        let act = self.get_act_btn_rect();

        // Header icon & title
        d2d.draw_info_icon(30.0, 25.0, (0.22, 0.74, 0.97, 1.0), 1.6);
        d2d.draw_text_simple(lang.about_title(), 44.0, 12.0, mw - 50.0, 38.0, 15.0, (1.0, 1.0, 1.0, 1.0), true, false);

        // Close button (X)
        let is_close_hov = self.hovered_btn == Some(ModalButton::Close);
        let close_cx = (close.0 + close.2) / 2.0;
        let close_cy = (close.1 + close.3) / 2.0;
        if is_close_hov {
            d2d.fill_rounded_rectangle(close.0, close.1, close.2, close.3, 7.0, (1.0, 0.23, 0.19, 0.85));
            d2d.draw_close_icon(close_cx, close_cy, 4.5, (1.0, 1.0, 1.0, 1.0), 1.8);
        } else {
            d2d.draw_close_icon(close_cx, close_cy, 4.5, (0.75, 0.77, 0.80, 1.0), 1.6);
        }

        // Header separator
        d2d.draw_line(16.0, 46.0, mw - 16.0, 46.0, (1.0, 1.0, 1.0, 0.12), 1.0);

        // Logo & Title
        d2d.draw_svg_logo(22.0, 58.0, 68.0, 104.0);
        d2d.draw_text_simple(concat!("DrawIt v", env!("CARGO_PKG_VERSION")), 78.0, 62.0, mw - 20.0, 84.0, 15.0, (1.0, 1.0, 1.0, 1.0), true, false);
        d2d.draw_text_simple(lang.about_subtitle(), 78.0, 85.0, mw - 20.0, 104.0, 11.5, (0.75, 0.78, 0.84, 1.0), false, false);

        // Divider
        d2d.draw_line(20.0, 116.0, mw - 20.0, 116.0, (1.0, 1.0, 1.0, 0.08), 1.0);

        // Bullets
        let mut cur_y = 126.0;
        for b in lang.about_bullets() {
            d2d.draw_text_simple(b, 24.0, cur_y, mw - 24.0, cur_y + 18.0, 11.5, (0.85, 0.88, 0.92, 1.0), false, false);
            cur_y += 21.0;
        }

        // Website Link Pill Button
        let web = self.get_website_btn_rect();
        let is_web_hov = self.hovered_btn == Some(ModalButton::Website);
        let web_bg = if is_web_hov {
            (0.04, 0.52, 1.0, 0.22)
        } else {
            (1.0, 1.0, 1.0, 0.06)
        };
        let web_border = if is_web_hov {
            (0.22, 0.74, 0.97, 0.70)
        } else {
            (1.0, 1.0, 1.0, 0.14)
        };
        let text_col = if is_web_hov {
            (0.35, 0.82, 1.0, 1.0)
        } else {
            (0.78, 0.82, 0.90, 1.0)
        };

        d2d.fill_rounded_rectangle(web.0, web.1, web.2, web.3, 7.0, web_bg);
        d2d.draw_rounded_rectangle(web.0, web.1, web.2, web.3, 7.0, web_border, 1.0);
        d2d.draw_globe_icon(web.0 + 18.0, (web.1 + web.3) / 2.0, text_col, 1.3);
        d2d.draw_text_simple("https://drawit.csuszy.dev/", web.0 + 30.0, web.1, web.2 - 24.0, web.3, 12.0, text_col, true, false);
        d2d.draw_external_link_icon(web.2 - 16.0, (web.1 + web.3) / 2.0, text_col, 1.3);

        // Action button
        let is_act_hov = self.hovered_btn == Some(ModalButton::Action);
        let act_bg = if is_act_hov { (0.04, 0.52, 1.0, 1.0) } else { (0.04, 0.52, 1.0, 0.88) };
        d2d.fill_rounded_rectangle(act.0, act.1, act.2, act.3, 8.0, act_bg);
        d2d.draw_rounded_rectangle(act.0, act.1, act.2, act.3, 8.0, (1.0, 1.0, 1.0, 0.3), 1.0);
        d2d.draw_text_simple(lang.about_btn_close(), act.0, act.1, act.2, act.3, 13.0, (1.0, 1.0, 1.0, 1.0), true, true);
    }

    fn render_help(&self, d2d: &D2DContext) {
        let mw = self.width;
        let lang = self.temp_settings.language;
        let close = self.get_close_btn_rect();
        let act = self.get_act_btn_rect();

        // Header icon & title
        d2d.draw_help_book_icon(30.0, 25.0, (0.22, 0.74, 0.97, 1.0), 1.6);
        d2d.draw_text_simple(lang.help_title(), 44.0, 12.0, mw - 50.0, 38.0, 15.0, (1.0, 1.0, 1.0, 1.0), true, false);

        // Close button (X)
        let is_close_hov = self.hovered_btn == Some(ModalButton::Close);
        let close_cx = (close.0 + close.2) / 2.0;
        let close_cy = (close.1 + close.3) / 2.0;
        if is_close_hov {
            d2d.fill_rounded_rectangle(close.0, close.1, close.2, close.3, 7.0, (1.0, 0.23, 0.19, 0.85));
            d2d.draw_close_icon(close_cx, close_cy, 4.5, (1.0, 1.0, 1.0, 1.0), 1.8);
        } else {
            d2d.draw_close_icon(close_cx, close_cy, 4.5, (0.75, 0.77, 0.80, 1.0), 1.6);
        }

        // Header separator
        d2d.draw_line(16.0, 46.0, mw - 16.0, 46.0, (1.0, 1.0, 1.0, 0.12), 1.0);

        let left_x = 22.0;
        let right_x = mw - 22.0;
        let mut cur_y = 56.0;

        // Group 1: Activation
        d2d.draw_text_simple(lang.help_group_activation(), left_x, cur_y, right_x, cur_y + 18.0, 12.5, (0.22, 0.74, 0.97, 1.0), true, false);
        cur_y += 20.0;
        let act_line = format!(
            "• {} ({})",
            self.temp_settings.global_hotkey,
            if lang == crate::i18n::Language::Hu { "bárhonnan a rendszerből" } else { "from anywhere in Windows" }
        );
        d2d.draw_text_simple(&act_line, left_x + 8.0, cur_y, right_x, cur_y + 18.0, 12.0, (0.85, 0.88, 0.92, 1.0), false, false);
        cur_y += 26.0;

        // Group 2: Tools
        d2d.draw_text_simple(lang.help_group_tools(), left_x, cur_y, right_x, cur_y + 18.0, 12.5, (0.22, 0.74, 0.97, 1.0), true, false);
        cur_y += 20.0;
        for line in lang.help_tool_lines() {
            d2d.draw_text_simple(line, left_x + 8.0, cur_y, right_x, cur_y + 17.0, 11.5, (0.85, 0.88, 0.92, 1.0), false, false);
            cur_y += 19.0;
        }
        cur_y += 8.0;

        // Group 3: Shortcuts
        d2d.draw_text_simple(lang.help_group_shortcuts(), left_x, cur_y, right_x, cur_y + 18.0, 12.5, (0.22, 0.74, 0.97, 1.0), true, false);
        cur_y += 20.0;
        for line in lang.help_shortcut_lines() {
            d2d.draw_text_simple(line, left_x + 8.0, cur_y, right_x, cur_y + 17.0, 11.5, (0.85, 0.88, 0.92, 1.0), false, false);
            cur_y += 19.0;
        }

        // Action button
        let is_act_hov = self.hovered_btn == Some(ModalButton::Action);
        let act_bg = if is_act_hov { (0.04, 0.52, 1.0, 1.0) } else { (0.04, 0.52, 1.0, 0.88) };
        d2d.fill_rounded_rectangle(act.0, act.1, act.2, act.3, 8.0, act_bg);
        d2d.draw_rounded_rectangle(act.0, act.1, act.2, act.3, 8.0, (1.0, 1.0, 1.0, 0.3), 1.0);
        d2d.draw_text_simple(lang.help_btn_ok(), act.0, act.1, act.2, act.3, 13.0, (1.0, 1.0, 1.0, 1.0), true, true);
    }

    fn render_settings(&self, d2d: &D2DContext) {
        let mw = self.width;
        let lang = self.temp_settings.language;
        let close = self.get_close_btn_rect();
        let act = self.get_act_btn_rect();

        // Header icon & title
        d2d.draw_gear_icon(30.0, 25.0, (0.22, 0.74, 0.97, 1.0), 1.6);
        d2d.draw_text_simple(lang.settings_title(), 44.0, 12.0, mw - 50.0, 38.0, 15.0, (1.0, 1.0, 1.0, 1.0), true, false);

        // Close button (X)
        let is_close_hov = self.hovered_btn == Some(ModalButton::Close);
        let close_cx = (close.0 + close.2) / 2.0;
        let close_cy = (close.1 + close.3) / 2.0;
        if is_close_hov {
            d2d.fill_rounded_rectangle(close.0, close.1, close.2, close.3, 7.0, (1.0, 0.23, 0.19, 0.85));
            d2d.draw_close_icon(close_cx, close_cy, 4.5, (1.0, 1.0, 1.0, 1.0), 1.8);
        } else {
            d2d.draw_close_icon(close_cx, close_cy, 4.5, (0.75, 0.77, 0.80, 1.0), 1.6);
        }

        // Header separator
        d2d.draw_line(16.0, 46.0, mw - 16.0, 46.0, (1.0, 1.0, 1.0, 0.12), 1.0);

        let left_x = 22.0;
        let right_x = mw - 22.0;
        let start_btn_x = left_x + 8.0;

        // Tab bar
        let tab_w = 140.0;
        let tab_h = 32.0;
        let tab_gap = 10.0;
        let tab0_x = start_btn_x;
        let tab1_x = start_btn_x + tab_w + tab_gap;
        let tab_y = 54.0;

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
        d2d.draw_line(16.0, 96.0, mw - 16.0, 96.0, (1.0, 1.0, 1.0, 0.10), 1.0);

        if self.settings_tab == 0 {
            // ==================== TAB 0: GENERAL ====================
            let mut cur_y = 110.0;

            // SECTION 1: Language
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
            d2d.draw_line(20.0, cur_y, mw - 20.0, cur_y, (1.0, 1.0, 1.0, 0.08), 1.0);
            cur_y += 14.0;

            // SECTION 2: Global Hotkey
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
            d2d.draw_line(20.0, cur_y, mw - 20.0, cur_y, (1.0, 1.0, 1.0, 0.08), 1.0);
            cur_y += 14.0;

            // SECTION 3: System Settings
            d2d.draw_text_simple(lang.settings_section_system(), left_x, cur_y, right_x, cur_y + 18.0, 12.5, (0.22, 0.74, 0.97, 1.0), true, false);
            cur_y += 24.0;

            // Autostart toggle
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

            // Updates check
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

            // Double-click speed slider (150 - 700 ms)
            let dbl_ms = self.temp_settings.double_click_ms.clamp(150, 700);
            d2d.draw_text_simple(
                &lang.settings_dblclick_speed(dbl_ms),
                left_x + 8.0,
                cur_y,
                right_x,
                cur_y + 18.0,
                12.0,
                (0.88, 0.90, 0.94, 1.0),
                false,
                false,
            );
            let sl_x1 = start_btn_x;
            let sl_x2 = right_x - 16.0;
            let sl_y = cur_y + 29.0;
            let frac = ((dbl_ms as f32 - 150.0) / 550.0).clamp(0.0, 1.0);
            let knob_x = sl_x1 + frac * (sl_x2 - sl_x1);

            d2d.fill_rounded_rectangle(sl_x1, sl_y - 3.0, sl_x2, sl_y + 3.0, 3.0, (1.0, 1.0, 1.0, 0.14));
            d2d.fill_rounded_rectangle(sl_x1, sl_y - 3.0, knob_x.max(sl_x1 + 4.0), sl_y + 3.0, 3.0, (0.04, 0.52, 1.0, 0.95));
            d2d.fill_ellipse(knob_x, sl_y, 7.5, 7.5, (1.0, 1.0, 1.0, 1.0));
            d2d.draw_ellipse(knob_x, sl_y, 7.5, 7.5, (0.04, 0.52, 1.0, 1.0), 2.0);
            d2d.draw_text_simple("150 ms", sl_x1, sl_y + 10.0, sl_x1 + 60.0, sl_y + 24.0, 10.0, (0.60, 0.65, 0.75, 1.0), false, false);
            d2d.draw_text_simple("700 ms", sl_x2 - 60.0, sl_y + 10.0, sl_x2, sl_y + 24.0, 10.0, (0.60, 0.65, 0.75, 1.0), false, false);
            cur_y += 58.0;

            // Separator line 3
            d2d.draw_line(20.0, cur_y, mw - 20.0, cur_y, (1.0, 1.0, 1.0, 0.08), 1.0);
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
                d2d.fill_rounded_rectangle(card_x1, card_y1, card_x2, card_y2, 8.0, (0.10, 0.45, 0.25, 0.25));
                d2d.draw_rounded_rectangle(card_x1, card_y1, card_x2, card_y2, 8.0, (0.25, 0.85, 0.45, 0.60), 1.0);
                d2d.draw_copy_text_icon(card_x1 + 20.0, (card_y1 + card_y2) / 2.0, (0.40, 1.0, 0.60, 1.0), 1.5);
                let title = lang.settings_ocr_active(&ocr_status.language_tag);
                d2d.draw_text_simple(&title, card_x1 + 38.0, card_y1 + 8.0, card_x2 - 12.0, card_y1 + 26.0, 12.0, (0.40, 1.0, 0.60, 1.0), true, false);
                d2d.draw_text_simple(lang.settings_ocr_active_desc(), card_x1 + 38.0, card_y1 + 28.0, card_x2 - 12.0, card_y2 - 6.0, 11.0, (0.80, 0.84, 0.90, 1.0), false, false);
            } else {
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
            let cur_y = 108.0;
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
            let grid_y = 166.0;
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
                d2d.fill_rounded_rectangle(x1, y1, x2, y2, 6.0, (1.0, 1.0, 1.0, 0.05));
                d2d.draw_rounded_rectangle(x1, y1, x2, y2, 6.0, (1.0, 1.0, 1.0, 0.10), 1.0);
                let icon_cx = x1 + 18.0;
                let icon_cy = (y1 + y2) / 2.0;
                let icon_col = if is_rebind { (1.0, 0.65, 0.0, 1.0) } else { (0.22, 0.74, 0.97, 1.0) };
                t.draw_icon(d2d, icon_cx, icon_cy, icon_col, 1.4);
                let label = t.label(lang);
                d2d.draw_text_simple(label, x1 + 36.0, y1, x2 - 52.0, y2, 12.0, (0.90, 0.92, 0.96, 1.0), false, false);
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
            d2d.draw_line(20.0, 392.0, mw - 20.0, 392.0, (1.0, 1.0, 1.0, 0.08), 1.0);

            // Notes
            d2d.draw_text_simple(lang.settings_kb_spring_note(), left_x + 8.0, 402.0, right_x, 418.0, 11.0, (0.75, 0.80, 0.88, 1.0), false, false);
            d2d.draw_text_simple(lang.settings_tip_1(), left_x + 8.0, 422.0, right_x, 438.0, 11.0, (0.65, 0.70, 0.78, 1.0), false, false);
            d2d.draw_text_simple(lang.settings_tip_2(), left_x + 8.0, 438.0, right_x, 454.0, 11.0, (0.65, 0.70, 0.78, 1.0), false, false);

            // Reset button
            let reset_y = 472.0;
            let reset_w = 260.0;
            d2d.fill_rounded_rectangle(start_btn_x, reset_y, start_btn_x + reset_w, reset_y + 32.0, 6.0, (1.0, 1.0, 1.0, 0.08));
            d2d.draw_rounded_rectangle(start_btn_x, reset_y, start_btn_x + reset_w, reset_y + 32.0, 6.0, (1.0, 1.0, 1.0, 0.18), 1.0);
            d2d.draw_refresh_icon(start_btn_x + 18.0, reset_y + 16.0, (0.85, 0.88, 0.94, 1.0), 1.4);
            d2d.draw_text_simple(lang.settings_kb_reset_btn(), start_btn_x + 28.0, reset_y, start_btn_x + reset_w, reset_y + 32.0, 11.5, (0.85, 0.88, 0.94, 1.0), true, true);
        }

        // Action button
        let is_act_hov = self.hovered_btn == Some(ModalButton::Action);
        let act_bg = if is_act_hov { (0.04, 0.52, 1.0, 1.0) } else { (0.04, 0.52, 1.0, 0.90) };
        d2d.fill_rounded_rectangle(act.0, act.1, act.2, act.3, 8.0, act_bg);
        d2d.draw_rounded_rectangle(act.0, act.1, act.2, act.3, 8.0, (1.0, 1.0, 1.0, 0.3), 1.0);
        d2d.draw_text_simple(lang.settings_btn_save(), act.0, act.1, act.2, act.3, 13.0, (1.0, 1.0, 1.0, 1.0), true, true);
    }
}

pub struct SettingsHitAreas {
    pub tab_rects: [(usize, (f32, f32, f32, f32)); 2],
    pub lang_rects: Vec<(crate::i18n::Language, (f32, f32, f32, f32))>,
    pub hk_rects: Vec<(String, (f32, f32, f32, f32))>,
    pub auto_r: (f32, f32, f32, f32),
    pub upd_r: (f32, f32, f32, f32),
    pub dblclick_slider_r: (f32, f32, f32, f32),
    pub tool_key_rects: Vec<(ToolMode, (f32, f32, f32, f32))>,
    pub reset_kb_r: (f32, f32, f32, f32),
}

impl DialogState {
    pub fn get_settings_hit_areas(&self) -> SettingsHitAreas {
        let mw = self.width;
        let left_x = 22.0;
        let right_x = mw - 22.0;
        let start_btn_x = left_x + 8.0;

        // Tabs
        let tab_w = 140.0;
        let tab_gap = 10.0;
        let tab_rects = [
            (0, (start_btn_x, 54.0, start_btn_x + tab_w, 86.0)),
            (1, (start_btn_x + tab_w + tab_gap, 54.0, start_btn_x + tab_w * 2.0 + tab_gap, 86.0)),
        ];

        // Tab 0
        let lang_w = 130.0;
        let lang_gap = 12.0;
        let lang_rects = vec![
            (crate::i18n::Language::Hu, (start_btn_x, 134.0, start_btn_x + lang_w, 166.0)),
            (crate::i18n::Language::En, (start_btn_x + lang_w + lang_gap, 134.0, start_btn_x + lang_w * 2.0 + lang_gap, 166.0)),
        ];

        let hk_options = ["Ctrl+2", "F8", "Ctrl+Alt+D", "Win+Alt+D"];
        let btn_w = 134.0;
        let btn_gap = 12.0;
        let mut hk_rects = Vec::new();
        for (i, opt) in hk_options.iter().enumerate() {
            let bx1 = start_btn_x + (i as f32) * (btn_w + btn_gap);
            hk_rects.push((opt.to_string(), (bx1, 224.0, bx1 + btn_w, 256.0)));
        }

        let auto_r = (left_x + 8.0, 316.0, right_x, 340.0);
        let upd_r = (left_x + 8.0, 350.0, right_x, 374.0);
        let dblclick_slider_r = (start_btn_x, 404.0, right_x - 16.0, 434.0);

        // Tab 1
        let col1_x = start_btn_x;
        let col_w = 280.0;
        let col2_x = start_btn_x + col_w + 16.0;
        let grid_y = 166.0;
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
            tool_key_rects.push((t, (col1_x, ry1, col1_x + col_w, ry1 + 30.0)));
        }
        for (i, &t) in col2_tools.iter().enumerate() {
            let ry1 = grid_y + (i as f32) * row_h;
            tool_key_rects.push((t, (col2_x, ry1, col2_x + col_w, ry1 + 30.0)));
        }

        let reset_kb_r = (start_btn_x, 472.0, start_btn_x + 260.0, 504.0);

        SettingsHitAreas {
            tab_rects,
            lang_rects,
            hk_rects,
            auto_r,
            upd_r,
            dblclick_slider_r,
            tool_key_rects,
            reset_kb_r,
        }
    }

    pub fn update_dblclick_slider(&mut self, mx: f32) {
        let hits = self.get_settings_hit_areas();
        let (x1, _, x2, _) = hits.dblclick_slider_r;
        let frac = ((mx - x1) / (x2 - x1).max(1.0)).clamp(0.0, 1.0);
        let raw_ms = 150.0 + frac * 550.0;
        let snapped = (((raw_ms / 10.0).round() as u32) * 10).clamp(150, 700);
        if self.temp_settings.double_click_ms != snapped {
            self.temp_settings.double_click_ms = snapped;
            self.render();
        }
    }
}

unsafe extern "system" fn dialog_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut DialogState;

    match msg {
        WM_SHOW_DIALOG => {
            if !ptr.is_null() {
                let state = &mut *ptr;
                let modal_id = wparam.0;
                let modal = match modal_id {
                    1 => ActiveModal::About,
                    2 => ActiveModal::Help,
                    3 => ActiveModal::Settings,
                    _ => ActiveModal::None,
                };
                state.open(modal);
            }
            LRESULT(0)
        }

        WM_NCHITTEST => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut rc = RECT::default();
            let _ = GetWindowRect(hwnd, &mut rc);
            let cx = x - rc.left;
            let cy = y - rc.top;

            if !ptr.is_null() {
                let state = &*ptr;
                // Top header drag area (y < 46) and not over close button (x < width - 42)
                if cy >= 0 && cy <= 46 && cx >= 0 && cx <= (state.width - 44.0) as i32 {
                    return LRESULT(2 /* HTCAPTION */);
                }
            }
            LRESULT(1 /* HTCLIENT */)
        }

        WM_PAINT => {
            if !ptr.is_null() {
                let state = &mut *ptr;
                state.render();
            }
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }

        WM_ERASEBKGND => LRESULT(1),

        WM_MOUSEMOVE => {
            if !ptr.is_null() {
                let state = &mut *ptr;
                let mx = (lparam.0 & 0xFFFF) as i16 as f32;
                let my = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;

                if state.is_dragging_dblclick_slider {
                    state.update_dblclick_slider(mx);
                    return LRESULT(0);
                }

                let close = state.get_close_btn_rect();
                let act = state.get_act_btn_rect();
                let web = state.get_website_btn_rect();

                let prev = state.hovered_btn;
                if mx >= close.0 && mx <= close.2 && my >= close.1 && my <= close.3 {
                    state.hovered_btn = Some(ModalButton::Close);
                } else if mx >= act.0 && mx <= act.2 && my >= act.1 && my <= act.3 {
                    state.hovered_btn = Some(ModalButton::Action);
                } else if state.modal == ActiveModal::About && mx >= web.0 && mx <= web.2 && my >= web.1 && my <= web.3 {
                    state.hovered_btn = Some(ModalButton::Website);
                } else {
                    state.hovered_btn = None;
                }

                if state.hovered_btn != prev {
                    state.render();
                }
            }
            LRESULT(0)
        }

        WM_LBUTTONDOWN => {
            if !ptr.is_null() {
                let state = &mut *ptr;
                let mx = (lparam.0 & 0xFFFF) as i16 as f32;
                let my = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;

                let close = state.get_close_btn_rect();
                let act = state.get_act_btn_rect();
                let web = state.get_website_btn_rect();

                // Close button (X)
                if mx >= close.0 && mx <= close.2 && my >= close.1 && my <= close.3 {
                    state.close();
                    return LRESULT(0);
                }

                // Website link button
                if state.modal == ActiveModal::About && mx >= web.0 && mx <= web.2 && my >= web.1 && my <= web.3 {
                    let url = w!("https://drawit.csuszy.dev/");
                    let op = w!("open");
                    unsafe {
                        let _ = ShellExecuteW(None, op, url, PCWSTR::null(), PCWSTR::null(), SW_SHOW);
                    }
                    return LRESULT(0);
                }

                // Action button ("Bezárás" / "Rendben" / "Mentés és Bezárás")
                if mx >= act.0 && mx <= act.2 && my >= act.1 && my <= act.3 {
                    if state.modal == ActiveModal::Settings {
                        save_settings(&state.temp_settings);
                        crate::tray::update_global_hotkey();
                        crate::toast::show_toast(state.temp_settings.language.toast_settings_saved());
                    }
                    state.close();
                    return LRESULT(0);
                }

                // Settings Controls
                if state.modal == ActiveModal::Settings {
                    let hits = state.get_settings_hit_areas();

                    // Tab switch
                    for &(tab_idx, r) in &hits.tab_rects {
                        if mx >= r.0 && mx <= r.2 && my >= r.1 && my <= r.3 {
                            state.settings_tab = tab_idx;
                            state.rebinding_tool = None;
                            state.render();
                            return LRESULT(0);
                        }
                    }

                    if state.settings_tab == 0 {
                        // Language
                        for &(l_code, r) in &hits.lang_rects {
                            if mx >= r.0 && mx <= r.2 && my >= r.1 && my <= r.3 {
                                state.temp_settings.language = l_code;
                                state.render();
                                return LRESULT(0);
                            }
                        }

                        // Hotkey
                        for (opt, r) in &hits.hk_rects {
                            if mx >= r.0 && mx <= r.2 && my >= r.1 && my <= r.3 {
                                state.temp_settings.global_hotkey = opt.clone();
                                state.render();
                                return LRESULT(0);
                            }
                        }

                        // Autostart
                        if mx >= hits.auto_r.0 && mx <= hits.auto_r.2 && my >= hits.auto_r.1 && my <= hits.auto_r.3 {
                            state.temp_settings.autostart = !state.temp_settings.autostart;
                            state.render();
                            return LRESULT(0);
                        }

                        // Update Check
                        if mx >= hits.upd_r.0 && mx <= hits.upd_r.2 && my >= hits.upd_r.1 && my <= hits.upd_r.3 {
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

                        // Double-click speed slider
                        if mx >= hits.dblclick_slider_r.0 - 8.0
                            && mx <= hits.dblclick_slider_r.2 + 8.0
                            && my >= hits.dblclick_slider_r.1
                            && my <= hits.dblclick_slider_r.3
                        {
                            state.is_dragging_dblclick_slider = true;
                            SetCapture(hwnd);
                            state.update_dblclick_slider(mx);
                            return LRESULT(0);
                        }
                    } else {
                        // Tab 1: Keybindings
                        for &(tool, r) in &hits.tool_key_rects {
                            if mx >= r.0 && mx <= r.2 && my >= r.1 && my <= r.3 {
                                state.rebinding_tool = if state.rebinding_tool == Some(tool) {
                                    None
                                } else {
                                    Some(tool)
                                };
                                state.render();
                                return LRESULT(0);
                            }
                        }

                        // Reset keybindings
                        if mx >= hits.reset_kb_r.0 && mx <= hits.reset_kb_r.2 && my >= hits.reset_kb_r.1 && my <= hits.reset_kb_r.3 {
                            state.temp_settings.keybindings = ToolKeybindings::default();
                            state.rebinding_tool = None;
                            crate::toast::show_toast(state.temp_settings.language.toast_kb_reset());
                            state.render();
                            return LRESULT(0);
                        }
                    }
                }
            }
            LRESULT(0)
        }

        WM_LBUTTONUP => {
            if !ptr.is_null() {
                let state = &mut *ptr;
                if state.is_dragging_dblclick_slider {
                    state.is_dragging_dblclick_slider = false;
                    let _ = ReleaseCapture();
                }
            }
            LRESULT(0)
        }

        WM_KEYDOWN => {
            let key = wparam.0 as u32;

            if !ptr.is_null() {
                let state = &mut *ptr;

                // Escape closes or cancels rebind
                if key == VK_ESCAPE.0 as u32 {
                    if state.rebinding_tool.is_some() {
                        state.rebinding_tool = None;
                        state.render();
                    } else {
                        state.close();
                    }
                    return LRESULT(0);
                }

                // Hotkey rebinding
                if let Some(tool) = state.rebinding_tool {
                    if (key >= 0x41 && key <= 0x5A) || (key >= 0x30 && key <= 0x39) {
                        let ch = (key as u8) as char;
                        state.temp_settings.keybindings.set_key(tool, ch);
                        state.rebinding_tool = None;
                        crate::toast::show_toast(&state.temp_settings.language.toast_kb_rebound(ch, tool.label(state.temp_settings.language)));
                        state.render();
                        return LRESULT(0);
                    }
                }

                // Return saves in Settings
                if key == 0x0D /* VK_RETURN */ && state.modal == ActiveModal::Settings {
                    save_settings(&state.temp_settings);
                    crate::tray::update_global_hotkey();
                    crate::toast::show_toast(state.temp_settings.language.toast_settings_saved());
                    state.close();
                    return LRESULT(0);
                }
            }
            LRESULT(0)
        }

        WM_SETCURSOR => {
            let hit = (lparam.0 & 0xFFFF) as u32;
            if hit == 1 /* HTCLIENT */ {
                if !ptr.is_null() {
                    let state = &*ptr;
                    let mut pt = POINT { x: 0, y: 0 };
                    let _ = GetCursorPos(&mut pt);
                    let mut rc = RECT::default();
                    let _ = GetWindowRect(hwnd, &mut rc);
                    let mx = (pt.x - rc.left) as f32;
                    let my = (pt.y - rc.top) as f32;

                    let close = state.get_close_btn_rect();
                    let act = state.get_act_btn_rect();
                    let web = state.get_website_btn_rect();

                    let is_hand = (mx >= close.0 && mx <= close.2 && my >= close.1 && my <= close.3)
                        || (mx >= act.0 && mx <= act.2 && my >= act.1 && my <= act.3)
                        || (state.modal == ActiveModal::About && mx >= web.0 && mx <= web.2 && my >= web.1 && my <= web.3);

                    if is_hand {
                        SetCursor(state.h_hand);
                        return LRESULT(1);
                    }

                    if state.modal == ActiveModal::Settings {
                        let hits = state.get_settings_hit_areas();
                        let in_tab = hits.tab_rects.iter().any(|(_, r)| mx >= r.0 && mx <= r.2 && my >= r.1 && my <= r.3);
                        let in_ctrl = if state.settings_tab == 0 {
                            hits.lang_rects.iter().any(|(_, r)| mx >= r.0 && mx <= r.2 && my >= r.1 && my <= r.3)
                                || hits.hk_rects.iter().any(|(_, r)| mx >= r.0 && mx <= r.2 && my >= r.1 && my <= r.3)
                                || (mx >= hits.auto_r.0 && mx <= hits.auto_r.2 && my >= hits.auto_r.1 && my <= hits.auto_r.3)
                                || (mx >= hits.upd_r.0 && mx <= hits.upd_r.2 && my >= hits.upd_r.1 && my <= hits.upd_r.3)
                                || (mx >= hits.dblclick_slider_r.0 - 8.0 && mx <= hits.dblclick_slider_r.2 + 8.0 && my >= hits.dblclick_slider_r.1 && my <= hits.dblclick_slider_r.3)
                        } else {
                            hits.tool_key_rects.iter().any(|(_, r)| mx >= r.0 && mx <= r.2 && my >= r.1 && my <= r.3)
                                || (mx >= hits.reset_kb_r.0 && mx <= hits.reset_kb_r.2 && my >= hits.reset_kb_r.1 && my <= hits.reset_kb_r.3)
                        };

                        if in_tab || in_ctrl {
                            SetCursor(state.h_hand);
                            return LRESULT(1);
                        }
                    }

                    SetCursor(state.h_arrow);
                    return LRESULT(1);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }

        WM_DESTROY => {
            if !ptr.is_null() {
                drop(Box::from_raw(ptr));
            }
            LRESULT(0)
        }

        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub fn init_dialog_window() -> Option<HWND> {
    unsafe {
        let h_instance = GetModuleHandleW(None).ok()?;
        let class_name = w!("DrawItDialogWindow");

        let ico_big = LoadImageW(
            h_instance,
            PCWSTR(1 as _),
            IMAGE_ICON,
            GetSystemMetrics(SM_CXICON),
            GetSystemMetrics(SM_CYICON),
            LR_DEFAULTCOLOR | LR_SHARED,
        ).unwrap_or(HANDLE(ptr::null_mut()));

        let ico_sm = LoadImageW(
            h_instance,
            PCWSTR(1 as _),
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            LR_DEFAULTCOLOR | LR_SHARED,
        ).unwrap_or(HANDLE(ptr::null_mut()));

        let wnd_class = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW | CS_DROPSHADOW,
            lpfnWndProc: Some(dialog_wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: h_instance.into(),
            hIcon: HICON(ico_big.0),
            hCursor: HCURSOR(ptr::null_mut()),
            hbrBackground: windows::Win32::Graphics::Gdi::HBRUSH(ptr::null_mut()),
            lpszMenuName: PCWSTR::null(),
            lpszClassName: class_name,
            hIconSm: HICON(ico_sm.0),
        };

        let _ = RegisterClassExW(&wnd_class);

        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            class_name,
            w!("DrawItDialog"),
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

        let state = Box::new(DialogState::new(hwnd));
        let state_ptr = Box::into_raw(state);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);

        if let Ok(mut lock) = GLOBAL_DIALOG_HWND.lock() {
            *lock = Some(hwnd.0 as isize);
        }

        Some(hwnd)
    }
}

pub fn show_dialog(modal: ActiveModal) {
    let modal_id = match modal {
        ActiveModal::About => 1,
        ActiveModal::Help => 2,
        ActiveModal::Settings => 3,
        ActiveModal::None => 0,
    };

    if let Ok(lock) = GLOBAL_DIALOG_HWND.lock() {
        if let Some(raw) = *lock {
            unsafe {
                let hwnd = HWND(raw as *mut _);
                let _ = PostMessageW(hwnd, WM_SHOW_DIALOG, WPARAM(modal_id), LPARAM(0));
            }
        }
    }
}
