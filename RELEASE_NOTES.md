# DrawIt v0.5.0

## Magyar (Újdonságok és Javítások)

### Újdonságok
- **Többsoros, átméretezhető Szövegdoboz (`T`)**:
  - Kattintással (`360 px`) vagy egérhúzással (`120–1800 px`) hozható létre az aktív monitoron belül, dinamikus magassággal és automatikus sortöréssel (`Enter`: új sor, `Ctrl + Enter` vagy `Esc`: mentés és bezárás).
  - Bal és jobb oldali méretező fülek, felső mozgató fogantyú, valamint teljes billentyűzetes szerkesztés (`Nyilak`, `Home`/`End`, `Ctrl+A`, `Ctrl+C`, `Ctrl+V`).
  - Választható **Árnyék** a betűkhöz és **Elmosott (frosted) háttér** opció a szövegdobozokhoz.
  - Bármilyen rajzeszközről **duplaklikkel** utólag is megnyitható, áthelyezhető és szerkeszthető a szövegdoboz (a duplaklikk érzékenysége a Beállításokban `150–700 ms` között csúszkával állítható).
- **Kézzel írható és másolható `#HEX` színkód**:
  - A színválasztóban közvetlenül szerkeszthető a `#HEX` mező (élő előnézettel, `#RGB` rövidítés támogatással, `Ctrl+V`/`Ctrl+C`-vel), mellette egykattintásos **Másolás** gombbal és vizuális visszajelzéssel.
- **Natív Microsoft Store háttérfrissítő (`StoreContext`)**:
  - A Store változat a `Windows.Services.Store.StoreContext` API segítségével automatikusan felismeri az elérhető Store frissítéseket, és alkalmazáson belül letölti/telepíti őket.
- **Frissített Súgó és dokumentáció**:
  - Kibővített `F1` súgóablak és teljes körű magyar/angol funkcióleírás.

### Javítások
- **Ragadó billentyűk és váratlan Snip (`S`) ugrás javítása**: A kivágás lezárása után az alapértelmezett eszköz megbízhatóan visszaáll, és több gyorsbillentyű együttes lenyomása (`rollover`) sem ragad be.
- **Magyar `AltGr` védelem**: Az `AltGr+...` leütése többé nem aktiválja véletlenül a `Ctrl`-hoz kötött rugós Nyíl eszközt.
- **Fókuszvesztés és rendszer-`Esc` javítás**: `Ctrl+S`, `F1`, `Alt+Tab` vagy párbeszédablakok megnyitásakor azonnal tisztulnak a lenyomva tartott segédbillentyűk, és az overlay nem lopja el globálisan az `Esc`-et más ablakoktól.
- **Élő globális gyorsbillentyű váltás**: A Beállításokban mentett aktiváló gomb azonnal, újraindítás nélkül élesül, és csak a kiválasztott egyetlen kombináció marad aktív.
- **Többi finomítás**: `3 px` alatti véletlen húzás nem hoz létre üres alakzatokat, a rajzkurzor elrejtődik szövegszerkesztés közben, és a kilógó elmosott szöveghátterek nem mintavételeznek képernyőhatáron kívülre.

---

## English (What's New & Fixes)

### New Features
- **Multi-Line Resizable Text Box (`T`)**:
  - Click (`360 px`) or click-and-drag (`120–1800 px`) to create wrapped multi-line boxes clamped to the active monitor, with dynamic auto-height (`Enter`: new line, `Ctrl + Enter` or `Esc`: save & exit).
  - Left/right width resize handles, top move grip, mouse hit-testing, and full text navigation (`Arrow keys`, `Home`/`End`, `Ctrl+A`, `Ctrl+C`, `Ctrl+V`).
  - Per-box **Shadow** and rounded **Blurred Frosted Backdrop** toggles.
  - **Double-click any existing text box from any tool** to edit, move, or resize it later, plus a new **Double-Click Speed (`150–700 ms`)** slider in Settings.
- **Editable & Copyable `#HEX` Color Code**:
  - Click the `#HEX` input in the Color Picker to manually type or paste (`Ctrl + V`) hex colors with live preview (`#RGB` shorthand supported), paired with an adjacent one-click **Copy** button and instant visual confirmation.
- **Native Microsoft Store Auto-Updater (`StoreContext`)**:
  - Store builds now automatically detect, download, and install Microsoft Store updates in-app via `Windows.Services.Store.StoreContext`.
- **Updated Help & Documentation**:
  - Expanded in-app `F1` Help guide and synchronized English/Hungarian documentation.

### Bug Fixes
- **Sticky/Spring Key & Snip (`S`) Hijack Fixes**: Reset `base_tool` cleanly after Snip copy/save/cancel, prune stale held keys with `GetAsyncKeyState`, and support multi-key rollover safely.
- **`AltGr` Guard**: Prevent non-US `AltGr` combos from falsely triggering the `Ctrl` spring-loaded Arrow tool.
- **Focus Loss & `Esc` Isolation**: Reset transient key/capture states cleanly on `WM_KILLFOCUS` / `WM_ACTIVATE`, and remove the system-wide `VK_ESCAPE` hotkey hook so dialogs keep their own `Esc`.
- **Live Single Global Hotkey**: Register only the configured global hotkey and re-apply it live when saving Settings.
- **Additional Polish**: Ignore tiny accidental `< 3 px` clicks for geometric shapes, hide brush cursor during text editing, and clamp blurred text-box backdrop sampling cleanly to bitmap bounds.
