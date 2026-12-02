# DrawIt – Gyors és Hordozható Képernyőrajzoló

<p align="center">
  <img src="img/DrawIt_logo.svg" width="130" height="130" alt="DrawIt Logo" />
  <br>
  <strong>DrawIt v0.5.0</strong>
  <br>
  <em>Villámgyors, hordozható képernyőannotáló, magyarázó és képmetsző segédprogram Windows 10 és 11 rendszerekre</em>
  <br><br>
  <a href="README.md"><strong>Magyar</strong></a> | <a href="README.en.md"><strong>English</strong></a> | <a href="funkciok.md"><strong>Részletes Funkciók</strong></a>
</p>

---

> [!TIP]
> **Részletes funkcióleírás és felhasználói kézikönyv:**
> A szoftver összes eszközének, billentyűparancsának és rejtett képességének kimerítő bemutatásához olvasd el a **[Részletes Funkcióleírás (funkciok.md)](funkciok.md)** kézikönyvet!

---

## Áttekintés

A **DrawIt** egyetlen önálló, rendkívül gyors és hardveresen gyorsított képernyőrajzoló eszköz. Kifejezetten oktatóknak, fejlesztőknek, bemutatót tartó előadóknak és mindennapi munkához készült, ahol fontos a képernyő azonnali feliratozása, magyarázata és a képernyőképek gyors exportálása.

Teljesen natív **Rust** nyelven készült, közvetlen **Direct2D** és **DirectWrite** grafikus gyorsítással:
* **Nulla külső függőség**: Nem igényel .NET keretrendszert, Visual C++ Redistributable csomagokat, sem más futtatókörnyezetet.
* **100% Hordozható (Portable)**: Nem igényel telepítést, nem szemetel a rendszerleíró adatbázisban, közvetlenül pendrive-ról vagy bármilyen mappából futtatható.
* **Beépített automatikus frissítéskezelő**: A hordozható változat a háttérben ellenőrzi a legújabb GitHub Releases kiadásokat és egy kattintással helyben frissít; a Microsoft Store változat natív `StoreContext` API-val automatikusan felismeri és telepíti a Store frissítéseket.
* **Jobb egérgombos gyors elvetés és kilépés**: Bármely megnyitott menü, pipetta, rajzolás vagy maga a rajzvászon egyetlen jobb egérkattintással azonnal bezárható.
* **Nem kér rendszergazdai jogot**: Standard felhasználói jogosultságokkal (`asInvoker`) azonnal elindul.
* **Minimális erőforrásigény**: Fájlmérete mindössze **~965 KB**, memóriahasználata elenyésző (~15-25 MB), és mikromásodperces késleltetéssel reagál.

---

## Képernyőképek és Funkciók

### 1. Lebegő vezérlősáv (Dokk)
![Lebegő vezérlősáv](img/drawit-toolbar.png)

* **Szabadon áthelyezhető**: A bal szélső fogantyúnál (`⋮⋮`) megfogva a képernyő bármely részére húzható.
* **Dinamikus eszközkijelzés**: A kiválasztott rajzeszköz gombja elegánsan kinyílik, és felirattal jeleníti meg a nevét, míg az inaktív ikonok kompaktak maradnak.
* **100% Vektoros grafika**: Minden egyes ikon és a logó is hardveresen gyorsított Direct2D vektoros geometriával rajzolódik ki, így 100%, 125%, 150% és 200% DPI-skálázás mellett is tökéletesen éles.

---

### 2. Színválasztó, Spektrum, HEX Szerkesztő és Pipetta
![Színválasztó és Pipetta](img/drawit-colors.png)

* **18 beépített gyorsszín**: Standard és dizájner pasztell árnyalatok azonnali kiválasztása.
* **Egyedi színskála (Hue & Lightness)**: Finomhangolható színkeverő élő színmintával.
* **Kézzel szerkeszthető & másolható `#HEX` kód**: A `#RRGGBB` mezőre kattintva kézzel is begépelhető vagy beilleszthető (`Ctrl + V`) a színkód (`#RGB` rövidítéssel is), élő előnézettel, mellette pedig egykattintásos **Másolás** gombbal (vagy `Ctrl + C`-vel) azonnal vágólapra másolható.
* **Képernyő-Pipetta**: Színmintavételezés a képernyő bármely pontjáról 7×-es nagyítóval és célkereszttel.
* **Átlátszatlanság és Vonalvastagság**: 25%, 50%, 75%, 100% opacitás és 2px–12px gyorsméretek, `−` / `+` finombeállítás, valamint görgővel szabályozható **Elmosás (Blur)** erősség (`10–100%`).

---

### 3. Többsoros Szövegdoboz és Képernyőkivágás (OCR)
![Képernyőkivágás](img/drawit-crop.png)

* **Többsoros, méretezhető Szövegdoboz (`T`)**: Kattintással vagy húzással hozható létre (`Enter`: új sor, automatikus sortörés), jobb/bal szélén méretezhető, fogantyúval mozgatható, kapcsolható **Árnyék** és **Elmosott (frosted) háttér** opciókkal, valamint **bármely rajzeszközről duplaklikkel** utólag szerkeszthető.
* **Rugalmas területkijelölés (`S`)**: Tetszőleges képernyőrészlet kijelölése.
* **Azonnali gombsor**:
  * **Másolás (`Ctrl + C`)**: Azonnali vágólapra helyezés más alkalmazásokba (Teams, Slack, Word, böngésző) való közvetlen beillesztéshez (`Ctrl + V`).
  * **Szöveg Másolás (OCR)**: Beépített natív Windows OCR motorral automatikusan kimásolja a kijelölt területen található szöveget.
  * **PNG és PDF mentés**: Veszteségmentes kép vagy méretarányos vektoros PDF generálása.

---

### 4. Digitális Vászon Módok
![Vászon módok](img/drawit-background.png)

A `Kijelző ▾` menüből négyféle munkakörnyezet választható:
* **Átlátszó**: Élő asztal és alkalmazások annotálása.
* **Elmosás (Blur)**: Az asztal hátterének elegáns elhomályosítása, hogy a magyarázatok kiemelkedjenek.
* **Fehértábla**: Klasszikus fehér prezentációs tábla.
* **Feketetábla**: Modern sötét jegyzettábla.

---

### 5. Többmonitoros Export
![Kijelző mentése](img/drawit-export.png)

* Külön-külön kiválasztható bármely csatlakoztatott monitor vagy a teljes virtuális asztal.
* Egyetlen kattintással menthető PNG vagy PDF formátumban, illetve másolható vágólapra.

---

## Gyorsbillentyűk és Rugós Eszközök (Hold-to-Switch)

A DrawIt professzionális rugós vezérlést támogat: nyomva tartás alatt ideiglenesen átvált az eszközre, elengedéskor pedig azonnal visszaugrik a korábbi eszközre.

### Rugós módosító billentyűk (Nyomva tartva)
| Billentyű | Ideiglenes eszköz | Működés |
| :--- | :--- | :--- |
| **`Shift`** | **Egyenes vonal (Line)** | Nyomva tartva egyenes vonalat húz, felengedve visszatér az előző eszközre |
| **`Ctrl`** | **Folyamatnyíl (Arrow)** | Nyomva tartva nyilat rajzol, felengedve visszatér az előző eszközre |
| **`Ctrl + Shift`** | **Számozott nyíl (Numbered Badge)** | Nyomva tartva automatikusan számozott nyilat rajzol (1, 2, 3...) |

### Hibrid rajzeszköz billentyűk (Gyors lenyomás = Váltás \| Nyomva tartás = Rugós ideiglenes rajz)
| Billentyű | Eszköz | Leírás |
| :--- | :--- | :--- |
| **`X`** | **Elmosás (Blur)** | Valós idejű elmosás (görgővel állítható erősség: 10–100%) |
| **`R`** | **Téglalap / Takarás** | Körvonalas vagy kitöltött téglalapmaszk (`M` gomb alapból Takarás) |
| **`C`** | **Kör (Circle)** | Kör / ellipszis rajzolása |
| **`T`** | **Szövegdoboz (Text)** | Többsoros, átméretezhető szövegdoboz árnyékkal és elmosott háttérrel |
| **`S`** | **Kivágás (Snip)** | Képernyőrészlet kijelölése, OCR szöveg- és képmásolás, PNG/PDF export |
| **`I`** | **Pipetta (Pipette)** | Szín mintavételezés a képernyőről 7×-es nagyítóval |
| **`P`** | **Ceruza / Toll (Pen)** | Szabadkézi toll |
| **`L`** | **Vonal (Line)** | Egyenes vonal rajzolása |
| **`A`** | **Nyíl (Arrow)** | Iránymutató nyíl (`AltGr`-barát magyar billentyűzetkezeléssel) |
| **`N`** | **Számozott nyíl** | Lépésről-lépésre számozás (1, 2, 3...) |

### Általános és Rendszer gyorsbillentyűk
| Billentyűkombináció | Funkció |
| :--- | :--- |
| **`Ctrl + 2`** *(vagy `F8`, `Ctrl + Alt + D`, `Win + Alt + D`)* | Rajzolófelület be- és kikapcsolása bárhonnan a rendszerből (mentéskor azonnal élesül) |
| **`Egérgörgő`** *(vagy `Ctrl + Görgő`)* | Vonalvastagság / Szövegméret állítása (1–32 px), vagy Blur erősség (10–100%) |
| **`Dupla kattintás szövegen`** | Bármely korábbi szövegdoboz azonnali újranyitása bármilyen eszközről |
| **`Esc`** *(vagy Jobb egérgomb)* | Szöveg mentése és bezárása / HEX szerkesztés visszavonása / Menük elvetése / Kilépés |
| **`Ctrl + Enter`** *(szövegben)* | Többsoros szövegdoboz mentése és bezárása (`Enter`: új sor) |
| **`Ctrl + Z`** | Visszavonás (Undo) |
| **`Ctrl + Y`** | Újra (Redo) |
| **`Delete`** | Rajzvászon letörlése és számláló újraindítása 1-ről |
| **`Ctrl + C`** | Kijelölt terület másolása a vágólapra |
| **`Ctrl + S`** | Aktuális képernyőkép mentése PNG fájlba |
| **`F1`** | Gyorsbillentyű-súgó megjelenítése |

---

## Beállítások és Hordozhatóság

A Dokkoló logó menüjéből vagy a tálca jobbklikkes menüjéből elérhető a **Beállítások** ablak, amely két fülre tagolódik:
* **Általános fül**:
  * **Nyelvválasztás**: Magyar és English felület dinamikus váltása.
  * **Globális indítóbillentyű testreszabása**: `Ctrl+2`, `F8`, `Ctrl+Alt+D`, vagy `Win+Alt+D` (mentés után újraindítás nélkül azonnal aktiválódik, kizárólag a választott kombinációval).
  * **Duplaklikk érzékenysége (150–700 ms csúszka)**: Finomhangolható késleltetés a szövegdobozokra való duplakattintás és az azonnali pontozás megkülönböztetéséhez.
  * **Windows indítás (Autostart)**: Beállítható, hogy a Windows indításakor azonnal fusson a tálcán a háttérben.
  * **Automatikus frissítéskeresés**: GitHub Releases frissítésellenőrzés (hordozható kiadásban) vagy natív Windows Store frissítés (`StoreContext` segítségével).
* **Gombkiosztás fül (Testreszabható rajzeszköz-billentyűk)**:
  * Mind a 12 rajzeszköz gyorsbillentyűje interaktívan, egyetlen kattintással és a kívánt új billentyű (`A`–`Z` vagy `0`–`9`) lenyomásával testreszabható.
  * Automatikus ütközésfeloldás: ha egy már használt billentyűt rendelsz egy másik eszközhöz, a szoftver intelligensen megcseréli a két gombot.
  * Egykattintásos visszaállítás a gyári alapértelmezett gombokra (*Alapértelmezett gombok visszaállítása*).
* **Hordozható konfiguráció**: Minden beállítás (a testreszabott gombkiosztással együtt) automatikusan a `DrawIt.json` fájlban tárolódik, így pendrive-ról futtatva is megőrzi a preferenciákat.

---

## Telepítés és Futtatás

A DrawIt többféle formátumban érhető el a [**GitHub Releases**](https://github.com/csuszy/DrawIt/releases/latest) oldalon:

* **Hordozható változat (Portable - Ajánlott)**: `DrawIt.exe` – nincs telepítés, pendrive-ról is azonnal fut, beépített frissítéskezelővel.
* **Microsoft Store / MSIX csomag**: [Telepítés a Microsoft Store-ból](ms-windows-store://pdp/?productid=9NHQC57FT5LQ) vagy közvetlenül telepíthető a `DrawIt.msix` csomag.
* **Microsoft Store Telepítő**: `DrawIt - Draw on Screen Installer.exe` – a Microsoft Store hivatalos telepítője.

### Közvetlen indítás
1. Töltse le a kívánt változatot a [**GitHub Releases**](https://github.com/csuszy/DrawIt/releases/latest) oldalról.
2. Indítsa el a programot.
3. A szoftver a tálca értesítési területén fut a háttérben. A **`Ctrl + 2`** billentyűkombinációval bármikor előhívható.
4. Frissítések: a DrawIt automatikusan jelzi az új verziókat, de a menüből a *„Frissítések keresése...”* opcióval bármikor manuálisan is ellenőrizhető.

> [!NOTE]
> **Windows SmartScreen figyelmeztetés:**
> Digitális tanúsítvánnyal még nem aláírt új önálló futtatható fájlok esetén a Windows megjelenítheti a kék védelmi ablakot. Kattintson a **További információ** gombra, majd a **Futtatás mindenképp** lehetőségre.
> <br><br>
> <img src="img/smartscreen-warning.png" width="360" alt="SmartScreen figyelmeztetés" />
> &nbsp;&nbsp;&nbsp;
> <img src="img/smartscreen-details.png" width="360" alt="SmartScreen részletek" />

---

## Fordítás forrásból

A projekt szabványos Rust eszköztárral építhető:

```powershell
# Követelmény: Rust 1.75+ (MSVC toolchain Windows 10/11-en)
git clone https://github.com/csuszy/DrawIt.git
cd DrawIt

# Debug build
cargo build

# Optimalizált, minimális méretű release build (~965 KB)
cargo build --release
```

A kész bináris a `target/release/drawit.exe` útvonalon jön létre.

---

## Licenc

Ez a szoftver személyes és üzleti célokra szabadon használható és terjeszthető.
Minden jog fenntartva © 2026 DrawIt Team.
