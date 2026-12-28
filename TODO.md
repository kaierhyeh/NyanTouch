# 開發待辦與路線圖 — にゃんタッチ (NyanTouch)

本文件記錄 **にゃんタッチ (NyanTouch)** 已完成的核心版本進度、接下來的跨平台支援、新桌面動物角色、外觀深度客製化、體驗強化項目，以及使用 **Antigravity Swarm（`/swarm`）** 進行平行協作開發的建議分工方式。

---

## ✅ 已完成（v0.2.0）
- [x] **正式更名 `にゃんタッチ (NyanTouch)`** 與執行檔更名為 `NyanTouch.exe`。
- [x] **原創黑底白線圓角方形肉球印章圖示**：純 Rust `build.rs` 產生 COFF `.rsrc` 內嵌多尺寸 `nyantouch.ico`，並支援高解析滿版大尺寸系統匣縮圖。
- [x] **世界座標釘腳轉身 ＋ ±40° 僅轉頭 ＋ 低頭注視游標**：徹底告別旋轉台滑步，精調前腳（`8.5`）、站立前腳掌（`0.95`）與舉爪滯空掌尖（`1.50`）。
- [x] **3D 骨架投影即時動態柔邊底影**：地板 XZ SDF 抽出 6 層平滑同心柔影＋落地腳掌接觸影，隨舉爪、奔跑、睡覺即時變形。
- [x] **3× 超採樣反鋸齒大字體 HiDPI 圓角設定面板**：實心白底卡片、支援雙螢幕混合 DPI 偵測、6 種毛色視覺按鈕與 `60%–170%` 無段大小拉桿。
- [x] **100% 紮實毛絨雙色緬因貓（銀虎斑／紅棕暖橘）** 與 3D 前後遮擋推金色毛線球動畫。
- [x] **完整模組化與 `CompanionSpecies` Trait 插件化抽離**：拆分共用核心引擎（`src/render/sdf.rs`、`src/render/shadow.rs`）與 `src/species/mod.rs`（`CompanionSpecies` Trait），將貓咪遷移至獨立模組 `src/species/cat/`，100% 通過物件安全多型測試，為後續 `/swarm` 平行開發新動物鋪好地基。

---

## 🎨 外觀深度客製化系統（Custom Appearance）
- [x] **眼睛樣式自由切換（Eye Style）**：
  - [x] **現行款（橢圓貼紙眼）**：目前的修長橢圓外框／帶瞳孔樣式。
  - [x] **圓環款（致敬簡約圓眼）**：偏正圓的空心外框圓眼（`○ ○`），可愛復古感更強。
  - [x] **實心圓豆豆眼**：圓滾滾的純實心圓眼（`● ●`，搭配小高光反光點）。
- [x] **自由調色盤（毛色與眼睛顏色調節）**：
  - [x] 支援自由調整**主毛色（Fur）**、**斑紋／副色（Stripe / Patch）**、**胸毛／圍脖色（Bib）**與**眼睛顏色（Eye Color）**。
  - [x] 在設定面板提供 12 色精選調色色票 ＋ HSV 無段彩虹拉桿即時預覽，並可一鍵還原預設毛色。
  - [x] 支援儲存與套用「自訂外觀預設（Custom Preset）」（搭配選配本機設定檔記憶）。

---

## 🐾 更多桌面動物角色與推薦擴充架構

### 目標新增角色
- [x] **🦈 鯊魚（Shark）**
  - 側向 S 形連續波浪尾鰭推進，轉彎時胸鰭自動傾斜壓彎。
  - 點擊 → 俏皮張嘴咬一口；滾輪 → 桶滾翻轉；待機 → 露出背鰭在水波紋底影上悠哉繞圈巡航。
- [x] **🦝 小熊貓（Red Panda）**
  - 蓬鬆環紋長尾、圓耳與招牌白臉頰斑紋。
  - 中鍵點擊或搖晃滑鼠 → 做出經典超萌的「**雙手舉高站立威嚇**」姿勢；待機捲起蓬鬆環紋尾打盹。
- [x] **🐦 球雀（很肥的球形麻雀／膨毛麻糬雀）**
  - 超級圓滾滾的球形身體 SDF、小短喙、小短翅與翹翹的短尾。
  - 移動：慢速時雙腳併攏「**蹦、蹦、蹦**」彈跳前進；滑鼠高速移動時張開小短翅**低空快速振翅撲騰滑翔**。
  - 點擊 → 歪頭快速啄桌面（連點連啄）；滾輪 → 整顆球原地打滾翻滾；待機 → 縮起小腳、膨毛變成一顆極致圓潤的**麻糬球（Puff-ball）**打盹！
- [ ] siamese cat
- [ ] bengal cat

### 🧩 推薦的擴充架構（Trait 插件化設計）
為了讓新增動物**完全不破壞原本的貓咪邏輯**，也不讓渲染檔再度膨脹，已抽出一層精簡的共用介面：
- [x] **共用核心引擎（`src/math.rs`、`src/render/sdf.rs`、`src/render/shadow.rs`）**：
  - 共用 `math.rs`（22° 投影、2-Bone IK、臨界阻尼彈簧）、`sdf.rs`（膠囊、橢圓、`smin`、Marching Squares）與 `shadow.rs`（3D 動態地板柔影）。
- [x] **定義 `CompanionSpecies` Trait（`src/species/mod.rs`）與獨立貓咪模組（`src/species/cat/`）**：
  - 每個動物各自獨立一個子資料夾（`src/species/cat/`、`src/species/shark/`、`src/species/red_panda/`、`src/species/sparrow/`），實作統一物件安全的 `CompanionSpecies` Trait（含輸入事件、`update`、`render`、`render_cursor_dot` 與睡眠／暫停狀態）。
  - **好處**：每隻新動物只需 ~300–500 行獨立程式碼、新增動物時零侵入既有角色，且**天然適合 Swarm 多代理平行各自開發一隻動物而不產生合併衝突**。

---

## 🍎 Apple macOS 原生支援
- [ ] **macOS 平台後端（`src/platform/macos.rs`）**：
  - [ ] 透過 Cocoa `NSWindow` 實作透明、置頂、完全點擊穿透的懸浮視窗（`isOpaque = false`、`backgroundColor = .clear`、`ignoresMouseEvents = true`、`level = .statusBar`、`collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]`）。
  - [ ] 將 `tiny-skia` 的 RGBA `Pixmap` 高速輸出至 `CGImage` / `CALayer`，並完整支援 Retina（`backingScaleFactor`）HiDPI 螢幕。
  - [ ] 透過 `NSEvent.addGlobalMonitorForEvents` / `CGEventTap` 監聽全域滑鼠移動、點擊與滾輪事件，首次啟動時提供清楚的**輔助使用（Accessibility）權限**引導提示。
  - [ ] 原生 macOS 選單列圖示（`NSStatusBar` / `NSStatusItem`）：沿用黑底白線肉球印章圖示，支援右鍵一鍵暫停／繼續、左鍵彈出圓角設定面板。
  - [ ] 系統音量鍵偵測（`NX_SYSDEFINED` / CoreAudio 監聽）以觸發 `MEOW!` 互動動畫。
- [ ] **跨平台自動化編譯與發布（`.github/workflows/release.yml`）**：
  - [ ] 建立 GitHub Actions 自動發布流程，一次建置 `windows-latest`（`NyanTouch.exe`）與 `macos-latest`（Apple Silicon `aarch64-apple-darwin` 與 Intel `x86_64-apple-darwin` 的 `.app.zip`）。
  - [ ] 於 README 補充 macOS Gatekeeper 首次開啟未簽章開源程式的說明（右鍵開啟或 `xattr -cr`）。

---

## ✨ 體驗、動態互動與安全性強化
- [x] **高速急煞折返爪痕（Skid / Brake Claw Marks）**：高速奔跑／快走時若滑鼠瞬間急折返（方向變化 > 115°），貓咪急煞前傾同時在地板留下 3 道卡通剎車爪痕與小揚塵，約 0.58 秒內平滑淡出。
- [x] **垂直急升跳躍撲抓游標（Vertical Leap / Pounce）**：滑鼠在貓咪上方且向上垂直加速度／速度超過門檻（附 1.85 秒防誤觸冷卻）時，貓咪先微蹲蓄力再斜向上躍起、雙前爪高舉撲抓（動態 3D 底影同步變淡縮小），隨後輕盈落地。
- [x] **日文（日本語）介面語系**：新增第三語系切換（`繁中`／`EN`／`日本語`），自動偵測系統語言並呼應 `にゃんタッチ` 品牌名稱。
- [ ] **選配內建音效（預設靜音）**：以純 Rust 即時合成輕量 WAV 並透過 Win32 `PlaySoundW` 非同步播放（喵聲、呼嚕聲、輕拍聲、麻雀啾啾聲），在設定面板提供獨立開關。
- [x] **以 Windows Core Audio（`IAudioEndpointVolumeCallback`）取代 `WH_KEYBOARD_LL`**：零鍵盤鉤子即可偵測系統音量變化，徹底消除未簽章執行檔可能遇到的防毒軟體／SmartScreen 啟發式誤報。
- [x] **選配本機設定檔記憶**：於設定面板提供 opt-in 開關，勾選後自動將毛色、眼睛樣式、自訂調色／預設、大小拉桿比例、定位點、音效與語系記憶於 `%APPDATA%\NyanTouch\settings.ini`（關閉時自動清除檔案）。
- [ ] **多隻夥伴列隊模式**：可選開關，一次召喚 2–3 隻不同毛色／動物彼此排隊跟隨游標。
- [ ] **Linux 桌面支援（`src/platform/linux.rs`）**：透過 Wayland `wlr-layer-shell` 或 X11 透明合成視窗搭配 StatusNotifierItem 系統匣實作。

---

## 🤖 使用 Antigravity Swarm（`/swarm`）平行推進本專案

### 什麼時候推薦開 Swarm？（兩階段策略）
1. **階段 0（先不用 Swarm，單對話打好地基）**：先由單一代理完成 `CompanionSpecies` Trait 介面抽離與 `src/species/cat/` 遷移，確認 `cargo test` 全過，避免多個 Worker 各自發明不相容的介面。
2. **階段 1（非常推薦開 `/swarm` 平行加速！）**：地基定型後，每隻動物與客製化 UI 各自擁有獨立資料夾，完全互不打架：
   - **平行組 A（三隻新動物＋視覺審查）**：
     - `worker-shark` → 獨立開發 `src/species/shark/`（S 波浪泳姿＋張嘴點擊＋桶滾）。
     - `worker-redpanda` → 獨立開發 `src/species/red_panda/`（環紋長尾＋舉手站立威嚇）。
     - `worker-sparrow` → 獨立開發 `src/species/sparrow/`（球雀蹦跳＋振翅滑翔＋膨毛麻糬球）。
     - `verifier` → 跑全部多角度快照測試、逐張檢查視覺外觀與 3D 動態陰影，確認零破圖。
   - **平行組 B（客製化系統＋跨平台／安全性強化）**：
     - `worker-customizer` → 實作眼睛三種樣式、自訂毛色／瞳色與設定面板調色 UI。
     - `worker-audio` → 實作選配音效與 `IAudioEndpointVolumeCallback` 取代 `WH_KEYBOARD_LL`。
     - `worker-macos` → 實作 `src/platform/macos.rs` 與 GitHub Actions 跨平台 Release 流程。
