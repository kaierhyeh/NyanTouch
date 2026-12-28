<a id="top-en"></a>

# にゃんタッチ (NyanTouch) <a href="#top-zh"><img align="right" height="30" src="https://img.shields.io/badge/中文-sienna?style=for-the-badge" alt="中文" /></a>

<p align="center">
  <img src="assets/nyantouch_icon.png" alt="にゃんタッチ (NyanTouch) Icon" width="110" />
</p>

A lightweight, clean-room procedural 2.5D sticker cat companion for Windows written in **pure Rust** using **Win32 Layered Windows** and **`tiny-skia`**. Every frame is generated in real time from an articulated 3D skeleton, 2D Signed Distance Field (SDF) smooth-min blending, and Marching Squares contouring—requiring **zero external sprite sheets** and compiling into a single **~765 KB** executable (`NyanTouch.exe`).

<p align="center">
  <img src="assets/preview.png" alt="にゃんタッチ (NyanTouch) Preview" width="94%" />
  <br/>
  <em>Live Procedural Rendering: Six coats (Black, Orange Tabby, White, Calico, Silver Tabby Maine Coon, Autumn Red Maine Coon) with real-time 2.5D IK physics, golden yarn ball, and crisp sticker outlines.</em>
</p>

## ✨ Features

- **Transparent & Click-Through Overlay**: Uses Win32 `UpdateLayeredWindow` with per-pixel alpha compositing (`WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST`), never blocking clicks on your desktop or apps.
- **Global Input Awareness**: Uses low-level Win32 mouse (`WH_MOUSE_LL`) and keyboard (`WH_KEYBOARD_LL`) hooks plus Windows system cursor inspection (`GetCursorInfo`) to react seamlessly across all applications, automatically unhooking whenever paused for zero OS mouse lag.
- **100% Procedural 2.5D Sticker Engine**:
  - 22° isometric projection with 4-node digitigrade feline limbs (analytic 2-Bone IK) and a 12-segment cascaded spring tail.
  - Real-time 2D SDF + Smooth-Min (`smin`) + Marching Squares contour extraction with Laplacian smoothing and fine die-cut sticker outlines.
  - **World-Space Foot Pinning & Natural Head-Only Glance**: Small cursor movements within ±40° turn only the cat's head while all 4 paws stay planted; larger turns pin grounded paws to world floor coordinates and step one paw at a time with zero podium sliding.
  - **3-Tier Locomotion**: Smoothly transitions between 4-beat **Walk**, diagonal 2-beat **Brisk Trot**, and a dynamic bounding **Gallop (Run)** with fluid counterbalance tail waves.
- **Six Coats & Continuous Size Slider**: Switch live between **Black**, **Orange Tabby**, **White**, **Calico**, and two illustration-style feathery **Maine Coons** (**Silver Tabby** & **Autumn Red-Brown** with spiky cheek ruffs, cascading lion chest mane, tall lynx ear plumes, whiskers, and feathered bottle-brush tail), with a smooth **60%–170% Size Slider**.
- **HiDPI Rounded Popover Settings Panel**: Automatically scales to your monitor DPI (`100%–250%`) with large, comfortable typography, 6 visual cat-head coat swatches, continuous size slider, instant toggles, and EN / 繁中 bilingual switching.
- **Cat-Styled Sticker Cursor Dot**: Precision hotspot indicator dot rendered in the exact same die-cut sticker style as your active cat coat so it stays crisp on both light and dark backgrounds.
- **Power-Saving Frame Pacing**: Runs at smooth 60 FPS (dynamic 1 ms multimedia timer only while awake & active) and automatically drops to ~20 FPS while curled up asleep, using only **~13 MB RAM**.
- **Built-in Bone Visualizer**: Toggle **Show Bones** from the settings panel to inspect the live 5-color skeletal rig.

## 🎮 Interactions & Controls <a href="#top-en"><img align="right" height="30" src="https://img.shields.io/badge/-%E2%86%91_TOP-sienna?style=for-the-badge" alt="↑ TOP" /></a>

| Input / Trigger | Cat Reaction |
| :--- | :--- |
| **Move Cursor** | Glances with head within ±40°, steps naturally to turn, and chases smoothly with Walk → Brisk Trot → Bounding Run |
| **Left / Right / Middle Click** | Diagonal paw wind-up & ground slam with golden impact dashes (Left / Right / Both paws) |
| **Hold Left Click & Drag** | Pushes a rolling **golden yarn ball** with both front paws and a loose trailing yarn tail (3D depth-occluded at all angles) |
| **Mouse Wheel Scroll** | Continuous belly-curled somersault roll with smooth deceleration & landing |
| **Gentle Shake (Near Cat)** | Trots in a happy tight circle with floating hearts & `(( ))` purr arcs |
| **Hard Fast Shake** | Accelerating tail-chase circle → dizzy flop with kicking paws & orbiting stars |
| **Volume Up / Down / Mute Keys** | Turns toward you with happy `∩ ∩` eyes, open fanged mouth, and a hand-drawn `MEOW!` / `...` bubble |
| **System Loading Cursor** | Sits attentively with an 8-spoke white spinner projected onto its forehead |
| **Idle / Wake Up** | Sits down → lies in sphinx crouch → drowsy heavy eyelids → curls up asleep (`Zzz`); gently waking triggers a 4-beat bowing **cat stretch** |

### System Tray Controls
- **Left-Click Tray Paw Icon**: Opens the HiDPI rounded **Settings Panel** with 6 visual coat buttons, continuous **Size Slider (`60%–170%`)**, toggle switches (Sticker Cursor Dot, Preview Loading, Show Bones), EN / 繁中 language toggle, Pause/Resume, and Exit—stays open while previewing changes and auto-dismisses when clicking outside or pressing `Esc`.
- **Right-Click Tray Paw Icon**: Instantly toggles **Pause / Resume** (hides or restores the cat and unhooks input hooks in one click).

## 🚀 Download & Compilation <a href="#top-en"><img align="right" height="30" src="https://img.shields.io/badge/-%E2%86%91_TOP-sienna?style=for-the-badge" alt="↑ TOP" /></a>

### Option 1: Pre-built Binary (Recommended)
Download `NyanTouch.exe` directly from the [GitHub Releases](../../releases) page and double-click to run—no installation or runtime dependencies required.

### Option 2: Build from Source (Windows)
This project pins `stable-x86_64-pc-windows-gnu` via `rust-toolchain.toml` (includes a bundled MinGW linker and pure-Rust COFF `.ico` embedder in `build.rs`, so **Visual Studio C++ Build Tools and `windres` are not required**).

```powershell
# 1. Install the minimal GNU toolchain (one-time setup)
rustup toolchain install stable-x86_64-pc-windows-gnu --profile minimal

# 2. Build the optimized single-file Release binary
cargo build --release

# (Optional) Run unit & visual snapshot tests -> target\snapshots\
cargo test --release
```

## 🛠️ Usage

```powershell
.\target\release\NyanTouch.exe
```

A minimalist monochrome cat-paw icon will appear in your Windows system tray (bottom-right). Single-instance protection prevents accidental duplicate launches.

## 📊 Performance, Architecture & Roadmap <a href="#top-en"><img align="right" height="30" src="https://img.shields.io/badge/-%E2%86%91_TOP-sienna?style=for-the-badge" alt="↑ TOP" /></a>

- **Binary size**: ~765 KB (Release with LTO + strip + embedded multi-size `.ico`, zero external runtime assets)
- **Memory footprint**: ~13 MB RAM
- **SDF render time**: < 0.3 ms per frame on CPU (`tiny-skia`)
- **Modular Codebase**:
  - `src/main.rs` — Thin entry point delegating to the active OS platform module.
  - `src/math.rs` — `Vec2`/`Vec3` math, 22° isometric projection, analytic 2-Bone IK, and critically damped springs.
  - `src/species/` — `mod.rs` (`CompanionSpecies` trait for multi-animal extensibility) and `cat/` (`mod.rs`, `gesture.rs`, `controller.rs`, `pose.rs`).
  - `src/render/` — `mod.rs` (cat renderer, cursor dot, paw stamp icon & `.ico` encoder), `sdf.rs` (shared 2D SDF / Marching Squares), `shadow.rs` (shared 2.5D dynamic planar shadow), `coats.rs`, `face_fx.rs`, `tests.rs`.
  - `src/ui/` — `mod.rs`, `panel.rs` (HiDPI rounded settings popover), `text.rs` (3× supersampled anti-aliased GDI text compositor).
  - `src/platform/` — `mod.rs`, `surface.rs` (Win32 layered DIB & dynamic 1 ms timer), `windows.rs` (overlay windows, hooks, tray icon, main loop).
  - `build.rs` — Pure-Rust x86_64 COFF `.rsrc` resource builder embedding `assets/nyantouch.ico` into `NyanTouch.exe`.
- **Roadmap**: See [TODO.md](TODO.md) for **custom eyes & color picker**, **new desktop animals** (Shark, Red Panda, Round Sparrow), and **macOS** support.

## 🗳️ Feedback & Vote for the Next Companion! <a href="#top-en"><img align="right" height="30" src="https://img.shields.io/badge/-%E2%86%91_TOP-sienna?style=for-the-badge" alt="↑ TOP" /></a>

Help decide which animal joins **にゃんタッチ (NyanTouch)** next! (🦈 Shark, 🦝 Red Panda, 🐦 Round Sparrow, ⚡ Pikachu, 👻 Gengar, or write in your own idea!)

<a href="https://docs.google.com/forms/d/e/1FAIpQLSdPlhnp1U6Bp3b0U8H_PR0P6GiR3KRGnDFbpUtwgbfQ4J6IoQ/viewform" target="_blank">
  <img height="36" src="https://img.shields.io/badge/🗳️_Vote_Now_/_填寫問卷投票-sienna?style=for-the-badge" alt="Vote Now" />
</a>

## 💡 Inspiration & License

- **Inspiration**: Conceptually inspired by [Cat Cursor](https://www.catcursor.space/). This project is an **independent, non-commercial clean-room implementation** written from scratch in Rust with zero copied code or external assets, and is **not affiliated with, endorsed by, or associated with** Cat Cursor or its creator.
- **License**: Released under the [Apache License 2.0](LICENSE).


<br/>

---

<br/>

<a id="top-zh"></a>

# にゃんタッチ (NyanTouch 桌面貓咪游標) <a href="#top-en"><img align="right" height="30" src="https://img.shields.io/badge/EN-sienna?style=for-the-badge" alt="EN" /></a>

<p align="center">
  <img src="assets/nyantouch_icon.png" alt="にゃんタッチ (NyanTouch) 圖示" width="110" />
</p>

一款以 **純 Rust**、**Win32 Layered Window** 與 **`tiny-skia`** 從零打造的輕量級 Windows 桌面 2.5D 貼紙貓游標。所有畫面皆由 3D 骨架物理、2D 符號距離場（SDF）平滑融合與 Marching Squares 輪廓即時算繪而成，**不需要任何外部 Sprite 圖檔**，編譯後僅為單一 **~765 KB** 執行檔（`NyanTouch.exe`）。

<p align="center">
  <img src="assets/preview.png" alt="にゃんタッチ (NyanTouch) 預覽" width="94%" />
  <br/>
  <em>即時程序化算繪：六種毛色（黑貓、橘貓、白貓、三花、銀虎斑緬因貓、紅棕緬因貓）搭配 2.5D 逆向運動學骨架、金色毛線球與精緻貼紙細白邊。</em>
</p>

## ✨ 核心特色

- **透明置頂、完全點擊穿透（Click-Through）**：採用 Win32 `UpdateLayeredWindow` 逐像素 Alpha 合成（`WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST`），完全不干擾桌面與任何軟體操作。
- **全域滑鼠與按鍵互動**：透過 Win32 低階滑鼠鉤子（`WH_MOUSE_LL`）、鍵盤鉤子（`WH_KEYBOARD_LL`）與系統游標偵測（`GetCursorInfo`）即時反應；暫停時自動卸載所有鉤子，對系統游標零負擔。
- **100% 原創 2.5D 程序化貼紙引擎**：
  - 22° 等角仰角投影、真實貓科 4 節點趾行式四肢（解析式 2-Bone IK）與 12 節三段串聯彈簧軟尾。
  - 即時 2D SDF + Smooth-Min（`smin`）+ Marching Squares 輪廓平滑化，呈現流暢有機的身體動態與細緻白邊。
  - **世界座標釘腳轉身＋±40° 僅轉頭**：游標在貓咪前方 ±40° 內微動時只轉頭張望、四腳穩穩踩地不動；大角度轉向時落地腳掌釘死在世界地板座標、一隻隻輪流抬起邁步，徹底告別「旋轉台滑步」。
  - **三段式自然步態**：隨滑鼠移動速度平滑切換四拍**慢走（Walk）**、對角二拍**快走（Trot）**與伸縮騰躍的**奔跑（Run）**，搭配自然流暢的平衡擺尾。
- **六種毛色與無段大小拉桿**：可即時切換**黑貓**、**橘貓（虎斑）**、**白貓**、**三花**，以及兩款插畫風羽狀長毛**緬因貓**（**銀虎斑**與**紅棕暖橘**，具備尖羽臉頰毛領、流瀑獅子大圍脖、高挑猞猁耳尖毛、細緻白鬍鬚與羽毛大毛尾），並支援 **`60%–170%` 無段大小拉桿**即時縮放。
- **自動 HiDPI 大字體圓角設定面板**：依螢幕縮放比例（`100%–250%`）自動放大並保持字體銳利清晰，內含 6 顆貓頭毛色視覺按鈕、無段大小拉桿、即時開關與 EN / 繁中雙語切換。
- **貓咪同款貼紙游標定位點**：與目前毛色同步的 2.5D 貼紙圓點（同步毛色、虎斑/三花紋理、細白/深灰貼紙外框與柔和底影），在淺色與深色背景皆清晰俐落。
- **動態省電降頻**：活動時自動啟用 1 ms 精準計時維持流暢 60 FPS，捲曲睡著後自動釋放並降頻至 ~20 FPS，記憶體僅佔 **~13 MB**。
- **內建骨架檢視模式（Show Bones）**：可從設定面板一鍵開啟 5 色骨架除錯疊層（綠：頭耳、黃：脊椎、紅/青：左右四肢、紫：12 節尾巴）。

## 🎮 互動動作與操作方式 <a href="#top-zh"><img align="right" height="30" src="https://img.shields.io/badge/-%E2%86%91_TOP-sienna?style=for-the-badge" alt="↑ TOP" /></a>

| 觸發方式 | 貓咪互動表現 |
| :--- | :--- |
| **移動滑鼠** | ±40° 內先轉頭張望、大角度真實釘腳轉身，並依距離切換 慢走 → 快走 → 奔跑 |
| **左鍵 / 右鍵 / 中鍵點擊** | 大幅度斜向舉爪拍擊（左爪 / 右爪 / 雙爪），並向外綻放三道金黃拍擊線 |
| **按住左鍵拖曳** | 雙前爪往前滾推**金色毛線球**（附地上短毛線尾巴，全角度具備真實 3D 前後遮擋） |
| **滾動滑鼠滾輪** | 尾巴蜷曲收於腹部、原地連續翻滾並平順落地展開 |
| **在貓咪附近輕柔來回搖晃** | 開心原地繞圈小跑，冒出粉紅愛心與 `(( ))` 呼嚕音波 |
| **快速劇烈搖晃滑鼠** | 加速繞圈追尾巴後暈倒翻肚踢腳，頭頂旋轉金黃小星星 |
| **按音量鍵（大聲 / 小聲 / 靜音）** | 轉頭露出開心彎眼 `∩ ∩` 與小尖牙張嘴，頭頂彈出手繪感 `MEOW!`（靜音顯示 `...`）氣泡 |
| **系統載入中（漏斗 / 轉圈游標）** | 歪頭坐定，額頭上出現 8 瓣旋轉白色載入動畫 |
| **停止操作 / 叫醒** | 坐下 → 獅身人面趴伏 → 半睜瞌睡眼 → 任意角度捲曲熟睡（尾巴靜止並飄出 `Zzz`）；輕輕叫醒會先做四拍連貫的**大伸懶腰** |

### 系統匣縮圖操作
- **左鍵點擊黑白灰貓掌縮圖**：彈出自動 HiDPI 圓角**設定卡片面板**，內含 6 顆視覺化毛色按鈕（可連續點擊即時試穿不自動關閉）、**無段大小滑動拉桿（`60%–170%`）**、貼紙定位點／常駐載入／顯示骨架開關、EN / 繁中語言即時切換，以及暫停與結束按鈕（點擊面板外部或按 `Esc` 自動收合）。
- **右鍵點擊縮圖**：一鍵直接**暫停 / 繼續**（快速隱藏或恢復貓咪與定位點）。

## 🚀 下載與編譯 <a href="#top-zh"><img align="right" height="30" src="https://img.shields.io/badge/-%E2%86%91_TOP-sienna?style=for-the-badge" alt="↑ TOP" /></a>

### 方式一：直接下載執行檔（最推薦）
前往本專案的 [GitHub Releases](../../releases) 頁面下載 `NyanTouch.exe`，雙擊即可直接執行，免安裝任何執行環境。

### 方式二：從原始碼自行編譯（Windows）
本專案透過 `rust-toolchain.toml` 固定使用 `stable-x86_64-pc-windows-gnu` 工具鏈，並由純 Rust `build.rs` 自動內嵌 `.ico` 資源（**不需安裝 Visual Studio Build Tools 或 `windres`**）。

```powershell
# 1. 安裝輕量 GNU 工具鏈（僅需一次）
rustup toolchain install stable-x86_64-pc-windows-gnu --profile minimal

# 2. 編譯最佳化單一 Release 執行檔
cargo build --release

# （選用）執行單元測試與視覺快照驗證 -> target\snapshots\
cargo test --release
```

## 🛠️ 執行方式

```powershell
.\target\release\NyanTouch.exe
```

啟動後 Windows 右下角系統匣會出現極簡黑白灰貓掌縮圖（內建單一實例防呆機制，重複點擊不會開啟多隻重疊）。

## 📊 效能、模組架構與未來規劃 <a href="#top-zh"><img align="right" height="30" src="https://img.shields.io/badge/-%E2%86%91_TOP-sienna?style=for-the-badge" alt="↑ TOP" /></a>

- **執行檔大小**：約 765 KB（開啟 LTO、strip 並內嵌多尺寸 `.ico`，無外部執行期素材）
- **記憶體佔用**：約 13 MB RAM
- **單幀 SDF 算繪耗時**：CPU 端 < 0.3 ms（`tiny-skia`）
- **模組化原始碼架構**：
  - `src/main.rs` — 極簡程式進入點，呼叫對應作業系統平台模組。
  - `src/math.rs` — `Vec2`/`Vec3` 向量運算、22° 正交投影、解析式 2-Bone IK 與臨界阻尼彈簧工具。
  - `src/species/` — `mod.rs`（跨動物共用的 `CompanionSpecies` Trait 插件介面）與 `cat/`（`mod.rs`、`gesture.rs`、`controller.rs`、`pose.rs`）。
  - `src/render/` — `mod.rs`（貓咪算繪、定位點、黑底白線肉球印章與 `.ico` 編碼器）、`sdf.rs`（共用 2D SDF／Marching Squares）、`shadow.rs`（共用 2.5D 動態柔邊底影）、`coats.rs`、`face_fx.rs`、`tests.rs`。
  - `src/ui/` — `mod.rs`、`panel.rs`（HiDPI 圓角設定面板）、`text.rs`（3× 超採樣反鋸齒 GDI 文字合成器）。
  - `src/platform/` — `mod.rs`、`surface.rs`（Win32 分層 DIB 與動態 1 ms 計時器）、`windows.rs`（透明視窗、輸入鉤子、系統匣與主迴圈）。
  - `build.rs` — 純 Rust x86_64 COFF `.rsrc` 產生器，自動將 `assets/nyantouch.ico` 內嵌至 `NyanTouch.exe`。
- **未來開發清單**：詳見 [TODO.md](TODO.md)（規劃 **眼睛與毛色深度客製化**、**新桌面動物角色**：鯊魚、小熊貓、球雀，以及 **Apple macOS 原生支援**）。

## 🗳️ 回饋問卷與票選下一隻夥伴！ <a href="#top-zh"><img align="right" height="30" src="https://img.shields.io/badge/-%E2%86%91_TOP-sienna?style=for-the-badge" alt="↑ TOP" /></a>

想知道你最希望 **にゃんタッチ (NyanTouch)** 下個版本加入哪隻桌面夥伴（🦈 鯊魚、🦝 小熊貓、🐦 球雀、⚡ 皮卡丘、👻 耿鬼，或自由填寫「其他」建議）！無須登入即可快速投票並查看即時結果摘要：

<a href="https://docs.google.com/forms/d/e/1FAIpQLSdPlhnp1U6Bp3b0U8H_PR0P6GiR3KRGnDFbpUtwgbfQ4J6IoQ/viewform" target="_blank">
  <img height="36" src="https://img.shields.io/badge/🗳️_立即票選下一隻夥伴-sienna?style=for-the-badge" alt="立即票選下一隻夥伴" />
</a>

## 🎨 畫師合作與新動物美術規格指南 <a href="#top-zh"><img align="right" height="30" src="https://img.shields.io/badge/-%E2%86%91_TOP-sienna?style=for-the-badge" alt="↑ TOP" /></a>

如果想邀請畫師朋友一起製作全新的桌面夥伴，受惠於已抽離的 `CompanionSpecies` 插件介面（`src/species/mod.rs`），**にゃんタッチ (NyanTouch)** 支援以下兩種合作路線：

### 路線 A：沿用 2.5D 程式骨架即時算繪（最省畫師工時 · 360° 絲滑轉向 · 執行檔極小）
適合畫師專注於角色設計、不需繪製上百張逐格動畫的情況。只需提供 **1 張角色設定表（PNG / JPG）**：
- **三視圖剪影**：正面、純側面、背面（附 1 張 45° 斜前角最佳），標示頭身比、耳朵、尾巴與四肢比例。
- **精準色票（HEX 色碼）**：主毛色、斑紋／副色、胸腹／臉頰色、眼睛顏色、鼻嘴／肉球色與貼紙描邊色。
- **3–4 張招牌表情／互動草圖**：睡覺蜷縮姿勢、待機／開心表情、點擊動作與特色道具／特效（例如竹葉、水花、膨毛抖動等），後續由程式端轉為 3D SDF 骨架即時貼紙算繪。

### 路線 B：純 2D 手繪逐格精靈圖（Sprite Sheet，100% 完整保留畫師筆觸）
適合想將畫師個人風格與筆觸原汁原味搬上桌面的情況（程式端只需實作對應 `SpriteSpecies` 即可無痛接入）：
- **畫布與格式**：單格統一正方形畫布（**`256 × 256 px`** 或 **`320 × 320 px`**），**透明背景 32-bit RGBA PNG**。
- **統一腳底錨點**：每張圖的「腳底接觸地面中心點」請對齊相同座標（例如 `(50%, 72%)`），避免切換動作時角色上下跳動。
- **貼紙白邊與陰影**：可直接繪製 `4–6 px` 圓潤白邊（或留乾淨透明邊緣由程式自動加邊）；**請勿將地板陰影畫死在圖檔內**，交由程式即時算繪動態底影會更自然。
- **方向數（善用水平翻轉工時減半）**：
  - **4 向（實際畫 3 組）**：朝下（正前）、朝上（正後）、朝右（朝左由程式自動鏡像）。
  - **8 向（實際畫 5 組）**：下、右下、右、右上、上（左側 3 向自動鏡像）。
- **建議基礎動作與張數（`8–12 FPS` 即可流暢可愛）**：
  - `idle`（待機呼吸，2–4 格）、`walk` / `run`（移動循環，4–6 格）、`sit` / `sleep`（坐下／熟睡，各 2–4 格）、`click`（點擊互動，3–5 格）、`happy` / `dizzy`（蹭蹭／暈眩，2–4 格），以及選配 `scroll`（滾輪翻滾／轉圈，4–6 格）。
- **交付與開源授權**：可交付整張 Sprite Sheet（附簡單 JSON 標註單格寬高與 FPS）或編號散圖（如 `walk_right_01.png`）。因本專案程式碼採 **Apache 2.0** 開源，公開前請先與畫師確認美術素材授權（例如 **CC BY-NC-SA 4.0** 或專屬署名授權並於 README 標註畫師連結）。

## 💡 靈感來源與授權

- **靈感來源**：本專案概念啟發自 [Cat Cursor](https://www.catcursor.space/)。所有 Rust 原始碼、3D 骨架演算法、SDF 算繪器、向量圖示與動畫邏輯皆為從零獨立撰寫之**非營利原創實作（Clean-Room Implementation）**，不含任何複製程式碼或外部圖檔，且**與 Cat Cursor 及其原作者無任何隸屬、合作或背書關係**。
- **開源授權**：採用 [Apache License 2.0](LICENSE) 釋出。
