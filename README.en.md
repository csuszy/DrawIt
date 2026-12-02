# DrawIt – Fast & Portable Screen Annotation Tool

<p align="center">
  <img src="img/DrawIt_logo.svg" width="130" height="130" alt="DrawIt Logo" />
  <br>
  <strong>DrawIt v0.5.0</strong>
  <br>
  <em>Lightning-fast, portable screen annotator, presenter, and snipping tool for Windows 10 & 11</em>
  <br><br>
  <a href="README.md"><strong>Magyar</strong></a> | <a href="README.en.md"><strong>English</strong></a> | <a href="FEATURES.md"><strong>Detailed Features</strong></a>
</p>

---

> [!TIP]
> **Comprehensive Feature Guide & User Manual:**
> For an in-depth breakdown of all 12 tools, spring-loaded key mechanics, color mixer, and digital canvas modes, see the **[Detailed Feature Guide (FEATURES.md)](FEATURES.md)**!

---

## Overview

**DrawIt** is a single standalone, high-speed, hardware-accelerated screen drawing and annotation tool. Built specifically for educators, developers, keynote speakers, and daily presentation workflows where instant visual explanations and quick screenshot exports are essential.

Built in 100% native **Rust** with direct **Direct2D** and **DirectWrite** GPU acceleration:
* **Zero External Dependencies**: Does not require .NET Framework, Visual C++ Redistributable packages, or any external runtimes.
* **100% Portable**: No installation required, zero Windows Registry clutter, runs directly from a USB drive or any local folder.
* **Built-in Auto-Updater**: The portable edition queries GitHub Releases directly in the background and updates itself in-place with one click; the Microsoft Store edition detects and installs Store updates automatically via native `StoreContext`.
* **Instant Right-Click Dismiss & Exit**: Any open popup, eyedropper, active drawing stroke, or the canvas itself can be dismissed instantly with a right click.
* **No Administrator Rights Needed**: Launches immediately with standard user privileges (`asInvoker`).
* **Minimal Footprint**: Binary size is only **~965 KB**, memory footprint is tiny (~15–25 MB), and reacts with microsecond latency.

---

## Screenshots & Features

### 1. Floating Toolbar (Dock)
![Floating Toolbar](img/drawit-toolbar.png)

* **Freely Draggable**: Grab the left handle (`⋮⋮`) to move the dock anywhere on your screen.
* **Dynamic Tool Display**: The active tool button expands with an elegant text label, while inactive tools remain compact.
* **100% Vector Graphics**: Every single icon and logo is drawn using hardware-accelerated Direct2D vector geometry—pin-sharp across 100%, 125%, 150%, and 200% DPI scaling.

---

### 2. Color Palette, Spectrum, Editable HEX & Eyedropper
![Color Palette and Picker](img/drawit-colors.png)

* **18 Built-in Preset Colors**: Quick selection of standard and designer pastel shades.
* **Custom Hue & Lightness Mixer**: Fine-tune any custom color with live swatch preview.
* **Editable & Copyable `#HEX` Input**: Click the `#RRGGBB` box to manually type or paste (`Ctrl + V`) any hex color (`#RGB` shorthand supported too) with live preview, and use the adjacent one-click **Copy** button (or `Ctrl + C`) to copy it to your clipboard anytime.
* **Screen Eyedropper**: Sample any pixel from your screen with a 7× zoom loupe and crosshair.
* **Opacity, Stroke Width & Blur Strength**: 25%, 50%, 75%, 100% opacity presets, 2px–12px quick thickness buttons with `−` / `+` fine adjustment, plus scroll-wheel control for stroke size or Blur intensity (`10–100%`).

---

### 3. Multi-Line Text Box & Screen Snipping (OCR)
![Screen Snipping](img/drawit-crop.png)

* **Multi-Line Resizable Text Box (`T`)**: Click or drag to create (`Enter`: new line with automatic word-wrap), resize width via left/right handles, reposition via top grip, toggle **Shadow** and **Blurred Frosted Backdrop**, and **double-click from any tool** to re-edit later.
* **Flexible Region Selection (`S`)**: Snip any rectangular portion of the display.
* **Instant Action Bar**:
  * **Copy (`Ctrl + C`)**: Instant clipboard copy for direct pasting into Slack, Teams, Word, or browsers (`Ctrl + V`).
  * **Copy Text (OCR)**: Extracts text inside the selection via native `Windows.Media.Ocr` directly to your clipboard.
  * **Save PNG & PDF**: Export lossless images or single-page vector-fitted PDF documents.

---

### 4. Digital Canvas Modes
![Canvas Modes](img/drawit-background.png)

Choose from 4 presentation backdrops from the `Canvas ▾` menu:
* **Transparent (Screen)**: Live annotation directly over your desktop and active windows.
* **Blurred Screen**: Elegant background blur so annotations pop out clearly.
* **Whiteboard**: Clean white presentation whiteboard.
* **Blackboard**: Modern dark chalkboard for high-contrast sketching.

---

### 5. Multi-Monitor Display Export
![Save Display](img/drawit-export.png)

* Select individual connected displays or capture the entire virtual desktop span.
* Export to PNG, PDF, or copy directly to clipboard with a single click.

---

## Shortcuts & Spring-Loaded Tools (Hold-to-Switch)

DrawIt features professional spring-loaded ("hold-to-switch") tool switching: hold down a key to temporarily switch tools, and release it to instantly snap back to your previous tool.

### Spring Modifier Keys (Hold down)
| Key | Temporary Tool | Behavior |
| :--- | :--- | :--- |
| **`Shift`** | **Straight Line (Line)** | Hold to draw straight lines; release to return to previous tool |
| **`Ctrl`** | **Process Arrow (Arrow)** | Hold to draw arrows; release to return to previous tool |
| **`Ctrl + Shift`** | **Numbered Badge** | Hold to draw sequential step-by-step numbered arrows (1, 2, 3...) |

### Hybrid Tool Shortcuts (Quick Tap = Switch | Hold = Spring-Loaded Temporary)
| Default Key | Tool | Description |
| :--- | :--- | :--- |
| **`P`** | **Pen / Freehand** | Smooth freehand drawing |
| **`L`** | **Line** | Straight line tool |
| **`A`** | **Arrow** | Directional pointer arrow |
| **`R`** | **Rectangle** | Outline rectangle framing |
| **`M`** | **Mask** | Solid filled rectangle to conceal sensitive information |
| **`C`** | **Circle** | Circle / ellipse outline |
| **`N`** | **Numbered Badge** | Step-by-step numbered marker |
| **`V`** | **Curved Line** | 3-point curved arc |
| **`T`** | **Text Box** | Multi-line wrapped text box with Shadow & Blurred backdrop |
| **`X`** | **Blur** | Real-time Gaussian blur (scroll wheel adjusts intensity `10–100%`) |
| **`S`** | **Snip** | Rectangular snip with Copy, Copy Text (OCR), PNG & PDF export |
| **`I`** | **Picker / Eyedropper** | Sample any pixel color from screen with 7× loupe |

### General & Global Shortcuts
| Shortcut | Action |
| :--- | :--- |
| **`Ctrl + 2`** *(or `F8`, `Ctrl + Alt + D`, `Win + Alt + D`)* | Toggle drawing overlay from anywhere in Windows (applies live on Save) |
| **`Mouse Wheel`** *(or `Ctrl + Wheel`)* | Adjust stroke thickness / font size (1–32 px), or Blur intensity (`10–100%`) |
| **`Double-Click Text Box`** | Re-open any existing text box for editing from any active tool |
| **`Esc`** *(or Right Click)* | Save & close text editor / Cancel HEX edit / Dismiss popups / Close overlay |
| **`Ctrl + Enter`** *(in text box)* | Save & exit multi-line text box (`Enter`: new line) |
| **`Ctrl + Z`** | Undo |
| **`Ctrl + Y`** | Redo |
| **`Delete`** | Clear all drawings and reset badge counter to #1 |
| **`Ctrl + C`** | Copy snipped region or display to clipboard |
| **`Ctrl + S`** | Quick export display to PNG |
| **`F1`** | Open help and shortcut guide |

---

## Settings & Portability

Open the **Settings** dialog from the toolbar logo menu or tray icon:
* **General Tab**:
  * **Language**: Dynamically switch between English and Magyar.
  * **Global Activation Hotkey**: Choose `Ctrl+2`, `F8`, `Ctrl+Alt+D`, or `Win+Alt+D` (updates live immediately upon Save).
  * **Double-Click Speed (150–700 ms slider)**: Tune double-click detection for re-editing text boxes from any tool without interfering with single clicks.
  * **Start with Windows (Autostart)**: Optional silent tray startup on user login.
  * **Automatic Update Checks**: Toggle GitHub release checks (portable) or native Microsoft Store background updates (`StoreContext`).
* **Keybindings Tab (Fully Customizable Shortcuts)**:
  * Customize shortcuts for all 12 drawing tools with a single click and pressing your desired key (`A`–`Z` or `0`–`9`).
  * Smart key swap: assigning an existing key automatically swaps with the previous tool to prevent conflicts.
  * Single-click factory reset (*Reset to Default Keys*).
* **Portable Configuration**: All settings and custom keybindings are automatically stored in `DrawIt.json`, keeping your preferences intact when running from a USB stick.

---

## Installation & Running

DrawIt is available in multiple formats on [**GitHub Releases**](https://github.com/csuszy/DrawIt/releases/latest):

* **Portable Version (Recommended)**: `DrawIt.exe` – zero installation, runs anywhere (including USB drives) with built-in auto-updater.
* **Microsoft Store / MSIX Package**: [Get it from Microsoft Store](ms-windows-store://pdp/?productid=9NHQC57FT5LQ) or install the standalone `DrawIt.msix` package.
* **Microsoft Store Installer**: `DrawIt - Draw on Screen Installer.exe` – official Microsoft Store installer.

### Getting Started
1. Download your preferred package from [**GitHub Releases**](https://github.com/csuszy/DrawIt/releases/latest).
2. Launch the application.
3. DrawIt sits quietly in your system tray notification area. Press **`Ctrl + 2`** anytime to start drawing.
4. Updates: DrawIt automatically notifies you when new releases are available, or check anytime from the menu via *Check for Updates...*.

> [!NOTE]
> **Windows SmartScreen Notice:**
> For new standalone executables not yet signed with an enterprise certificate, Windows may display a blue SmartScreen prompt. Click **More info** and then **Run anyway**.

---

## Building from Source

Build using standard Rust tools:

```powershell
# Prerequisites: Rust 1.75+ (MSVC toolchain on Windows 10/11)
git clone https://github.com/csuszy/DrawIt.git
cd DrawIt

# Debug build
cargo build

# Optimized release build (~965 KB)
cargo build --release
```

The compiled binary will be placed at `target/release/drawit.exe`.

---

## License

This software is freely available for personal and commercial use.
All rights reserved © 2026 DrawIt Team.
