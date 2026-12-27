# Neko (Desktop Cat Companion) <a href="#neko-桌面貓咪游標"><img align="right" height="30" src="https://img.shields.io/badge/中文-sienna?style=for-the-badge" alt="中文" /></a>

A lightweight, clean-room procedural 2.5D sticker cat cursor overlay for Windows written in **pure Rust** using **Win32 Layered Windows** and **`tiny-skia`**. Every frame is generated in real time from an articulated 3D skeleton, 2D Signed Distance Field (SDF) smooth-min blending, and Marching Squares contouring—requiring **zero external sprite sheets** and compiling into a single **~640 KB** executable.

<p align="center">
  <img src="assets/preview.png" alt="Neko Cat Cursor Preview" width="90%" />
  <br/>
  <em>Live Procedural Rendering: Five coats (Black, Orange Tabby, White, Calico, Silver Tabby Maine Coon) with real-time 2.5D IK physics and crisp sticker outlines.</em>
</p>

## ✨ Features

- **Transparent & Click-Through Overlay**: Uses Win32 `UpdateLayeredWindow` with per-pixel alpha compositing (`WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST`), never blocking clicks on your desktop or apps.
- **Global Input Awareness**: Uses low-level Win32 mouse (`WH_MOUSE_LL`) and keyboard (`WH_KEYBOARD_LL`) hooks plus Windows system cursor inspection (`GetCursorInfo`) to react seamlessly across all applications.
- **100% Procedural 2.5D Sticker Engine**:
  - 22° isometric projection with 4-node digitigrade feline limbs (analytic 2-Bone IK) and a 12-segment cascaded spring tail.
  - Real-time 2D SDF + Smooth-Min (`smin`) + Marching Squares contour extraction with Laplacian smoothing and fine die-cut sticker outlines.
  - **3-Tier Locomotion**: Smoothly transitions between 4-beat **Walk**, diagonal 2-beat **Brisk Trot**, and a dynamic bounding **Gallop (Run)** with fluid counterbalance tail waves.
- **Five Coats & Four Sizes**: Switch live between **Black**, **Orange Tabby**, **White**, **Calico**, and a fluffy **Silver Tabby Maine Coon** (complete with tall lynx-tipped ears, snowy lion ruff, olive-gold eyes, and plush bottle-brush tail), in **Small**, **Medium**, **Large (default)**, or **XL**.
- **Cat-Styled Sticker Cursor Dot**: Precision hotspot indicator dot rendered in the exact same die-cut sticker style as your active cat coat (matching fur, stripes/patches, sticker border, and soft ground shadow) so it stays crisp on both light and dark backgrounds.
- **Power-Saving Frame Pacing**: Runs at 60 FPS when active and automatically drops to ~20 FPS while curled up asleep, using only **~13 MB RAM**.
- **Built-in Bone Visualizer**: Toggle **Show Bones** from the tray menu to inspect the live 5-color skeletal rig (head/ears, spine, left/right limbs, and 12-joint tail).

## 🎮 Interactions & Controls <a href="#neko-desktop-cat-companion"><img align="right" height="30" src="https://img.shields.io/badge/-%E2%86%91_TOP-sienna?style=for-the-badge" alt="↑ TOP" /></a>

| Input / Trigger | Cat Reaction |
| :--- | :--- |
| **Move Cursor** | Follows smoothly with Walk → Brisk Trot → Bounding Run |
| **Left / Right / Middle Click** | Diagonal paw wind-up & ground slam with golden impact dashes (Left / Right / Both paws) |
| **Hold Left Click & Drag** | Spawns a rolling red yarn ball connected by a dynamic curved thread |
| **Mouse Wheel Scroll** | Continuous belly-curled somersault roll with smooth deceleration & landing |
| **Gentle Shake (Near Cat)** | Trots in a happy tight circle with floating hearts & `(( ))` purr arcs |
| **Hard Fast Shake** | Accelerating tail-chase circle → dizzy flop with kicking paws & orbiting stars |
| **Volume Up / Down / Mute Keys** | Turns toward you with happy `∩ ∩` eyes, open fanged mouth, and a hand-drawn `MEOW!` / `...` bubble |
| **System Loading Cursor** | Sits attentively with an 8-spoke white spinner projected onto its forehead |
| **Idle / Wake Up** | Sits down → lies in sphinx crouch → drowsy heavy eyelids → curls up asleep (`Zzz`); gently waking triggers a bowing **cat stretch** |

### System Tray Controls
- **Left-Click Tray Icon**: Opens a modern rounded **Popover Settings Panel** with 5 visual coat preview buttons, a continuous **Size Slider (`60%–170%`)**, instant toggle switches (Sticker Cursor Dot, Preview Loading, Show Bones), EN / 繁中 language toggle, Pause/Resume, and Exit—stays open while previewing changes and auto-dismisses when clicking outside.
- **Right-Click Tray Icon**: Instantly toggle **Pause / Resume** (hides or restores the cat and cursor dot in one click).

## 🚀 Download & Compilation <a href="#neko-desktop-cat-companion"><img align="right" height="30" src="https://img.shields.io/badge/-%E2%86%91_TOP-sienna?style=for-the-badge" alt="↑ TOP" /></a>

### Option 1: Pre-built Binary (Recommended)
Download `rust-cat-cursor.exe` directly from the [GitHub Releases](../../releases) page and double-click to run—no installation or runtime dependencies required.

### Option 2: Build from Source (Windows)
This project pins `stable-x86_64-pc-windows-gnu` via `rust-toolchain.toml` (includes a bundled MinGW linker, so **Visual Studio C++ Build Tools are not required**).

```powershell
# 1. Install the minimal GNU toolchain (one-time setup)
rustup toolchain install stable-x86_64-pc-windows-gnu --profile minimal

# 2. Build the optimized single-file Release binary
cargo build --release

# (Optional) Run snapshot verification tests -> target\snapshots\
cargo test --release
```

## 🛠️ Usage

```powershell
.\target\release\rust-cat-cursor.exe
```

A black cat icon will appear in your Windows system tray (bottom-right). Single-instance protection prevents accidental duplicate launches.

## 📊 Performance & Architecture <a href="#neko-desktop-cat-companion"><img align="right" height="30" src="https://img.shields.io/badge/-%E2%86%91_TOP-sienna?style=for-the-badge" alt="↑ TOP" /></a>

- **Binary size**: ~640 KB (Release with LTO + strip, zero external assets)
- **Memory footprint**: ~13 MB RAM
- **SDF render time**: < 0.3 ms per frame on CPU (`tiny-skia`)
- **Codebase structure**:
  - `src/main.rs` — Win32 layered overlay windows, single-instance mutex, global input hooks, system tray UI, and frame loop.
  - `src/cat.rs` — 3D articulated cat rig, state machine, locomotion gaits, IK solver integration, spring tail physics, and shake gesture detector.
  - `src/render.rs` — 2D SDF evaluator, Smooth-Min blending, Marching Squares contour smoother, coat markings, facial expressions, VFX, and snapshot test suite.
  - `src/math.rs` — `Vec2`/`Vec3` math, 22° isometric projection, analytic 2-Bone IK, and critically damped spring helpers.

## 💡 Inspiration & License

- **Inspiration**: Conceptually inspired by [Cat Cursor](https://www.catcursor.space/). This project is an **independent, non-commercial clean-room implementation** written from scratch in Rust with zero copied code or external assets, and is **not affiliated with, endorsed by, or associated with** Cat Cursor or its creator.
- **License**: Released under the [Apache License 2.0](LICENSE).


<br/>

---

<br/>

# Neko (桌面貓咪游標) <a href="#neko-desktop-cat-companion"><img align="right" height="30" src="https://img.shields.io/badge/-TOP-sienna?style=for-the-badge" alt="TOP" /></a>

一款以 **純 Rust**、**Win32 Layered Window** 與 **`tiny-skia`** 從零打造的輕量級 Windows 桌面 2.5D 貼紙貓游標。所有畫面皆由 3D 骨架物理、2D 符號距離場（SDF）平滑融合與 Marching Squares 輪廓即時算繪而成，**不需要任何外部 Sprite 圖檔**，編譯後僅為單一 **~640 KB** 執行檔。

<p align="center">
  <img src="assets/preview.png" alt="Neko 桌面貓咪游標預覽" width="90%" />
  <br/>
  <em>即時程序化算繪：五種毛色（黑貓、橘貓、白貓、三花、銀虎斑緬因貓）搭配 2.5D 逆向運動學骨架與精緻貼紙細白邊。</em>
</p>

## ✨ 核心特色

- **透明置頂、完全點擊穿透（Click-Through）**：採用 Win32 `UpdateLayeredWindow` 逐像素 Alpha 合成（`WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST`），完全不干擾桌面與任何軟體操作。
- **全域滑鼠與按鍵互動**：透過 Win32 低階滑鼠鉤子（`WH_MOUSE_LL`）、鍵盤鉤子（`WH_KEYBOARD_LL`）與系統游標偵測（`GetCursorInfo`），在所有視窗上即時做出反應。
- **100% 原創 2.5D 程序化貼紙引擎**：
  - 22° 等角仰角投影、真實貓科 4 節點趾行式四肢（解析式 2-Bone IK）與 12 節三段串聯彈簧軟尾。
  - 即時 2D SDF + Smooth-Min（`smin`）+ Marching Squares 輪廓平滑化，呈現流暢有機的身體動態與細緻白邊。
  - **三段式自然步態**：隨滑鼠移動速度平滑切換四拍**慢走（Walk）**、對角二拍**快走（Trot）**與伸縮騰躍的**奔跑（Run）**，搭配自然流暢的平衡擺尾。
- **五種毛色與四段尺寸**：可即時切換**黑貓**、**橘貓（虎斑）**、**白貓**、**三花**與超蓬鬆的**銀虎斑緬因貓（Maine Coon）**（具備高挑猞猁耳尖毛、雪白大圍脖、橄欖金雙眼與超蓬鬆毛刷大尾巴），並提供**小 / 中 / 大（預設）/ 特大**尺寸。
- **貓咪同款貼紙游標定位點**：與目前毛色同步的 2.5D 貼紙圓點（同步毛色、虎斑/三花紋理、細白/深灰貼紙外框與柔和底影），在淺色與深色背景皆清晰俐落。
- **自動省電降頻**：活動時維持流暢 60 FPS，捲曲睡著後自動降頻至 ~20 FPS，記憶體僅佔 **~13 MB**。
- **內建骨架檢視模式（Show Bones）**：可從系統匣選單一鍵開啟 5 色骨架除錯疊層（綠：頭耳、黃：脊椎、紅/青：左右四肢、紫：12 節尾巴）。

## 🎮 互動動作與操作方式 <a href="#neko-桌面貓咪游標"><img align="right" height="30" src="https://img.shields.io/badge/-%E2%86%91_TOP-sienna?style=for-the-badge" alt="↑ TOP" /></a>

| 觸發方式 | 貓咪互動表現 |
| :--- | :--- |
| **移動滑鼠** | 自動追蹤游標，依速度切換 慢走 → 快走 → 奔跑 |
| **左鍵 / 右鍵 / 中鍵點擊** | 大幅度斜向舉爪拍擊（左爪 / 右爪 / 雙爪），並向外綻放三道金黃拍擊線 |
| **按住左鍵拖曳** | 出現滾動的紅色毛線球與動態彎曲紅毛線，貓咪一邊追一邊拍打 |
| **滾動滑鼠滾輪** | 尾巴蜷曲收於腹部、原地連續翻滾並平順落地展開 |
| **在貓咪附近輕柔來回搖晃** | 開心原地繞圈小跑，冒出粉紅愛心與 `(( ))` 呼嚕音波 |
| **快速劇烈搖晃滑鼠** | 加速繞圈追尾巴後暈倒翻肚踢腳，頭頂旋轉金黃小星星 |
| **按音量鍵（大聲 / 小聲 / 靜音）** | 轉頭露出開心彎眼 `∩ ∩` 與小尖牙張嘴，頭頂彈出手繪感 `MEOW!`（靜音顯示 `...`）氣泡 |
| **系統載入中（漏斗 / 轉圈游標）** | 歪頭坐定，額頭上出現 8 瓣旋轉白色載入動畫 |
| **停止操作 / 叫醒** | 坐下 → 獅身人面趴伏 → 半睜瞌睡眼 → 任意角度捲曲熟睡（尾巴靜止並飄出 `Zzz`）；輕輕叫醒會先做可愛的**伸懶腰** |

### 系統匣縮圖操作
- **左鍵點擊縮圖**：彈出圓角**現代化設定卡片面板**，內含 5 顆視覺化毛色按鈕（可連續點擊即時試穿不自動關閉）、**無段大小滑動拉桿（`60%–170%`）**、貼紙定位點／常駐載入／顯示骨架開關、EN / 繁中語言即時切換，以及暫停與結束按鈕（點擊面板外部或按 `Esc` 自動收合）。
- **右鍵點擊縮圖**：一鍵直接**暫停 / 繼續**（快速隱藏或恢復貓咪與定位點）。

## 🚀 下載與編譯 <a href="#neko-桌面貓咪游標"><img align="right" height="30" src="https://img.shields.io/badge/-%E2%86%91_TOP-sienna?style=for-the-badge" alt="↑ TOP" /></a>

### 方式一：直接下載執行檔（最推薦）
前往本專案的 [GitHub Releases](../../releases) 頁面下載 `rust-cat-cursor.exe`，雙擊即可直接執行，免安裝任何執行環境。

### 方式二：從原始碼自行編譯（Windows）
本專案透過 `rust-toolchain.toml` 固定使用 `stable-x86_64-pc-windows-gnu` 工具鏈（內建 MinGW 連結器，**不需安裝 Visual Studio Build Tools**）。

```powershell
# 1. 安裝輕量 GNU 工具鏈（僅需一次）
rustup toolchain install stable-x86_64-pc-windows-gnu --profile minimal

# 2. 編譯最佳化單一 Release 執行檔
cargo build --release

# （選用）執行多狀態渲染測試，輸出 PNG 預覽圖至 target\snapshots\
cargo test --release
```

## 🛠️ 執行方式

```powershell
.\target\release\rust-cat-cursor.exe
```

啟動後 Windows 右下角系統匣會出現小黑貓縮圖（內建單一實例防呆機制，重複點擊不會開啟多隻重疊）。

## 📊 效能與專案架構 <a href="#neko-桌面貓咪游標"><img align="right" height="30" src="https://img.shields.io/badge/-%E2%86%91_TOP-sienna?style=for-the-badge" alt="↑ TOP" /></a>

- **執行檔大小**：約 640 KB（開啟 LTO 與 strip，無外部素材）
- **記憶體佔用**：約 13 MB RAM
- **單幀 SDF 算繪耗時**：CPU 端 < 0.3 ms（`tiny-skia`）
- **檔案架構**：
  - `src/main.rs` — Win32 透明分層視窗、單一實例互斥鎖、全域滑鼠/鍵盤鉤子、系統匣選單與主迴圈。
  - `src/cat.rs` — 3D 骨架姿態運算、狀態機、三段步態、IK 四肢、串聯彈簧軟尾物理與手勢偵測器。
  - `src/render.rs` — 2D SDF 場評估、Smooth-Min 融合、Marching Squares 輪廓平滑化、毛色花紋、表情、特效與快照測試。
  - `src/math.rs` — `Vec2`/`Vec3` 向量運算、22° 正交投影、解析式 2-Bone IK 與臨界阻尼彈簧工具。

## 💡 靈感來源與授權

- **靈感來源**：本專案概念啟發自 [Cat Cursor](https://www.catcursor.space/)。所有 Rust 原始碼、3D 骨架演算法、SDF 算繪器與動畫邏輯皆為從零獨立撰寫之**非營利原創實作（Clean-Room Implementation）**，不含任何複製程式碼或外部圖檔，且**與 Cat Cursor 及其原作者無任何隸屬、合作或背書關係**。
- **開源授權**：採用 [Apache License 2.0](LICENSE) 釋出。
