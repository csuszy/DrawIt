# Changelog

Minden jelentősebb változás a **DrawIt** projektben.  
All notable changes to **DrawIt** are documented in this file.

---

## [v0.5.0] – 2026-12-02

### Magyar
#### Újdonságok
- **Többsoros, átméretezhető Szövegdoboz (`T`)**:
  - Kattintással (`360 px`) vagy egérhúzással (`120–1800 px`) létrehozható, automatikus sortöréssel (`IDWriteTextLayout`) és dinamikusan növekvő magassággal.
  - Bal/jobb oldalsó szélesség-méretező fülek és felső mozgató fogantyú.
  - Kapcsolható **Árnyék** és lekerekített **Elmosott (frosted) háttér** opciók.
  - `Enter`: új sor; `Esc` / `Ctrl + Enter` / mellékattintás / `Kész`: mentés és visszatérés a rajzfelülethez; teljes `Ctrl+A` / `Ctrl+C` / `Ctrl+V` és nyilas kurzorkezelés.
  - **Bármely eszközről duplaklikkel** újranyitható meglévő szövegdoboz, plusz állítható **Duplaklikk érzékenysége (`150–700 ms`) csúszka** a Beállításokban.
- **Kézzel szerkeszthető és másolható `#HEX` színkód**:
  - Írható/beilleszthető (`#RRGGBB` vagy `#RGB`) hex mező élő előnézettel és melletti egykattintásos vágólap-másolás gombbal (`Ctrl+C` / kattintás).
- **Natív Microsoft Store automatikus frissítéskezelő (`StoreContext`)**:
  - Store kiadásokban a `Windows.Services.Store.StoreContext` API automatikusan felismeri és alkalmazáson belül letölti/telepíti a frissítéseket.
- **Frissített Súgó (`F1`) és kétnyelvű dokumentáció** (`README.md`, `README.en.md`, `funkciok.md`, `FEATURES.md`, weboldal).

#### Javítások
- Megszüntetve a `Snip` használat utáni váratlan `Snip` módba visszaugrás (`base_tool` visszaállítás).
- `AltGr`-védelem magyar billentyűzeten (nem vált véletlen `Ctrl` spring-nyílra).
- `WM_KILLFOCUS` / `WM_ACTIVATE` fókuszvesztéskor azonnali billentyű- és egérkapás-reset (`held_tool_keys`, időzítők, `ReleaseCapture`).
- Csak a kiválasztott egyetlen globális gyorsbillentyű regisztrálása és azonnali élő újraregisztrálása mentéskor (`tray.rs` / `dialog.rs`).
- Rendszerszintű `VK_ESCAPE` hotkey eltávolítása (nem nyúlja le az `Esc`-et felugró mentés/beállítás ablakoktól).
- `< 3 px` véletlen húzások szűrése geometriai alakzatoknál, ecsetkurzor elrejtése szövegszerkesztés közben, többmonitoros szövegdoboz-határolás és biztonságos elmosott háttér-kivágás (`draw_bitmap_crop` clamp).

### English
#### Added
- **Multi-Line Resizable Text Box (`T`)**:
  - Click (`360 px`) or click-and-drag (`120–1800 px`) creation with `IDWriteTextLayout` word-wrap and dynamic height.
  - Left/right width resize handles and top drag grip; per-box **Shadow** and frosted **Blurred Backdrop** toggles.
  - `Enter` for newline; `Esc` / `Ctrl+Enter` / click outside / Done to save and return to drawing; full `Ctrl+A` / `Ctrl+C` / `Ctrl+V` and caret navigation.
  - **Cross-tool double-click re-editing** plus configurable **Double-Click Speed (`150–700 ms`)** slider in Settings.
- **Editable & Copyable `#HEX` Input**:
  - Type or paste `#RRGGBB` / `#RGB` colors directly with live preview, paired with a one-click clipboard **Copy** button.
- **Native Microsoft Store Auto-Updater (`StoreContext`)**:
  - Automatic Store update discovery, download, and installation via `Windows.Services.Store.StoreContext`.
- **Updated Help (`F1`) & Bilingual Documentation** (`README.md`, `README.en.md`, `funkciok.md`, `FEATURES.md`, website).

#### Fixed
- Prevent `base_tool` from sticking on `Snip` after copy/save/cancel and fix multi-key rollover release handling.
- Filter out `AltGr` (`VK_CONTROL` + `VK_RMENU`) so spring `Arrow` never triggers erroneously.
- Reset transient key/drag state cleanly on `WM_KILLFOCUS` / `WM_ACTIVATE` and remove global `VK_ESCAPE` hook stealing `Esc` from dialogs.
- Register only the configured global hotkey and re-register live when saving Settings.
- Ignore `< 3 px` accidental drag shapes, hide brush cursor over active text editor, clamp new text boxes to active monitor, and clamp blur backdrop sampling bounds.

---

## [v0.4.1] – 2026-11-29
- Floating Win32 Settings / Help / About dialogs above the canvas.
- Swept-back arrow styling, per-action blur intensity (`10%–100%` via mouse wheel), and layered HUD toast notifications.

## [v0.4.0] – 2026-11-28
- Native Windows OCR (`Windows.Media.Ocr`) **Copy Text** button in Snip mode.
- Automatic Windows system language detection (`HU` / `EN`) and MSIX Store startup task (`windows.startupTask`).

## [v0.3.0] – 2026-11-27
- Fully customizable tool keybindings with conflict auto-swap, 100% vector Direct2D icons, extended 18-color palette, and bilingual guides.

## [v0.2.0] – 2026-11-25
- Spring-loaded modifiers (`Shift`, `Ctrl`, `Ctrl+Shift`), hybrid hold/tap shortcuts, and Settings dialog with `DrawIt.json` persistence.
