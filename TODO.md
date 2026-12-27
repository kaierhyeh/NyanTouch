# 開發待辦與路線圖 — にゃんタッチ (NyanTouch)

本文件記錄 **にゃんタッチ (NyanTouch)** 已完成的核心版本進度、接下來的跨平台支援、新桌面動物角色、體驗強化項目，以及使用 **Antigravity Swarm（`/swarm`）** 進行平行協作開發的建議分工方式。

---

## ✅ 已完成（v0.2.0）
- [x] **正式更名 `にゃんタッチ (NyanTouch)`** 與執行檔更名為 `NyanTouch.exe`。
- [x] **原創黑白灰向量貓掌圖示**：純 Rust `build.rs` 產生 COFF `.rsrc` 內嵌多尺寸 `nyantouch.ico`，並支援高解析滿版大尺寸系統匣縮圖。
- [x] **世界座標釘腳轉身 ＋ ±40° 僅轉頭**：徹底告別旋轉台滑步，並精調前腳比例（`8.5`）、站立前腳掌（`0.95`）與點擊舉爪滯空掌尖（`1.50`）。
- [x] **3× 超採樣反鋸齒大字體 HiDPI 圓角設定面板**：實心白底卡片、支援雙螢幕混合 DPI 偵測、6 種毛色視覺按鈕與 `60%–170%` 無段大小拉桿。
- [x] **100% 紮實毛絨雙色緬因貓（銀虎斑／紅棕暖橘）** 與 3D 前後遮擋推金色毛線球動畫。
- [x] **完整模組化重構與安全穩定性加固**：拆分為 `src/cat/`、`src/render/`、`src/ui/`、`src/platform/`，補齊 GDI 資源釋放、溢位防護與暫停即時喚醒。

---

## 🍎 Apple macOS 原生支援
- [ ] **macOS 平台後端（`src/platform/macos.rs`）**：
  - [ ] 透過 Cocoa `NSWindow` 實作透明、置頂、完全點擊穿透的懸浮視窗（`isOpaque = false`、`backgroundColor = .clear`、`ignoresMouseEvents = true`、`level = .statusBar`、`collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]`）。
  - [ ] 將 `tiny-skia` 的 RGBA `Pixmap` 高速輸出至 `CGImage` / `CALayer`，並完整支援 Retina（`backingScaleFactor`）HiDPI 螢幕。
  - [ ] 透過 `NSEvent.addGlobalMonitorForEvents` / `CGEventTap` 監聽全域滑鼠移動、點擊與滾輪事件，首次啟動時提供清楚的**輔助使用（Accessibility）權限**引導提示。
  - [ ] 原生 macOS 選單列圖示（`NSStatusBar` / `NSStatusItem`）：沿用黑白灰向量貓掌圖示，支援右鍵一鍵暫停／繼續、左鍵彈出圓角設定面板。
  - [ ] 系統音量鍵偵測（`NX_SYSDEFINED` / CoreAudio 監聽）以觸發 `MEOW!` 互動動畫。
- [ ] **跨平台自動化編譯與發布（`.github/workflows/release.yml`）**：
  - [ ] 建立 GitHub Actions 自動發布流程，一次建置 `windows-latest`（`NyanTouch.exe`）與 `macos-latest`（Apple Silicon `aarch64-apple-darwin` 與 Intel `x86_64-apple-darwin` 的 `.app.zip`）。
  - [ ] 於 README 補充 macOS Gatekeeper 首次開啟未簽章開源程式的說明（右鍵開啟或 `xattr -cr`）。

---

## 🐾 更多桌面動物角色
基於已模組化的 `src/render/sdf.rs`（2D SDF＋平滑融合引擎）與 `src/cat/` 3D 骨架架構擴充：
- [ ] **🦈 鯊魚**
  - 側向 S 形連續波浪尾鰭推進，轉彎時胸鰭自動傾斜壓彎。
  - 點擊 → 俏皮張嘴咬一口；滾輪 → 桶滾翻轉；待機 → 露出背鰭在水波底影上悠哉繞圈巡航。
- [ ] **🐕 柴犬／柯基**
  - 蓬鬆甜甜圈捲尾（柴犬）或快速抖動的短胖屁屁（柯基）、有彈性的小跑步態、吐舌微笑待機、點擊豎耳拍地板、搖晃滑鼠觸發興奮暴衝（Zoomies）。
- [ ] **🐇 兔子**
  - 真實彈跳拋物線移動（壓低蓄力 → 彈性起跳 → 輕盈落地）、會微微抖動的長垂耳／立耳、動鼻子與縮成一團的吐司睡姿。
- [ ] **🦊 狐狸**
  - 尖挺修長的口鼻與大白尖蓬鬆狐尾，睡覺時把大尾巴緊緊蓋住鼻子；點擊觸發可愛的撲抓動作。
- [ ] **🦝 小熊貓**
  - 蓬鬆環紋長尾，中鍵點擊或搖晃滑鼠時做出經典的「雙手舉高站立威嚇」超萌姿勢。
- [ ] **🐧 企鵝**
  - 慢速移動時左右搖擺走路，滑鼠高速移動時自動趴下切換成**肚皮滑雪橇模式**！
- [ ] **🦎 六角恐龍／🐙 小章魚**
  - 運用程序化 SDF Smooth-Min 的軟性觸手與外鰓物理，展現流體有機手感。

---

## ✨ 體驗、介面與安全性強化
- [ ] **日文（日本語）介面語系**：新增第三語系切換（`繁中`／`EN`／`日本語`），呼應 `にゃんタッチ` 品牌名稱。
- [ ] **選配內建音效（預設靜音）**：以 Win32 `PlaySoundW` 內嵌輕量可愛音效（喵聲、呼嚕聲、輕拍聲），在設定面板提供獨立開關。
- [ ] **以 Windows Core Audio（`IAudioEndpointVolumeCallback`）取代 `WH_KEYBOARD_LL`**：零鍵盤鉤子即可偵測系統音量變化，徹底消除未簽章執行檔可能遇到的防毒軟體／SmartScreen 啟發式誤報。
- [ ] **選配本機設定檔記憶**：允許使用者選擇是否記住上次選定的毛色、大小拉桿比例、貼紙定位點開關與介面語言。
- [ ] **多隻夥伴列隊模式**：可選開關，一次召喚 2–3 隻不同毛色／動物彼此排隊跟隨游標。
- [ ] **Linux 桌面支援（`src/platform/linux.rs`）**：透過 Wayland `wlr-layer-shell` 或 X11 透明合成視窗搭配 StatusNotifierItem 系統匣實作。

---

## 🤖 使用 Antigravity Swarm（`/swarm`）平行推進本專案

### 什麼是 Antigravity Swarm（`/swarm`）？
**Swarm** 是 Antigravity 的**多代理平行協作團隊模式**：
- **指揮官（Coordinator）＋ 多名專職 Worker**：主對話擔任指揮官，將大需求拆解成多條獨立戰線，分派給不同角色的 Agent 同步開發。
- **獨立上下文與隔離工作區（Git Worktree / Branch）**：每個寫程式的 Worker 擁有自己的上下文與獨立工作副本，同時改程式、編譯、跑測試皆互不干擾，完成後再由指揮官審查與合併。
- **共享留言板（Shared Message Board）**：成員在共享看板上回報進度、交接與請驗證者（Verifier）挑錯；休眠待命的成員**不消耗 Token**。
- **使用方式**：在輸入框輸入 `/swarm`（或跨階段大型專案改用 `/teamwork`）並寫明目標與驗收標準即可；適合**可拆成多條平行任務線**的功能開發，單一問題除錯則使用一般對話或 `/boost` 更輕量。

### 套用到 にゃんタッチ (NyanTouch) 的推薦分工範例

1. **一次平行開發多隻新動物角色**：
   - `worker-shark`：在獨立工作區實作 `src/animals/shark/`（3D 側向波浪游動骨架＋流線型鰭尾 SDF）。
   - `worker-shiba`：同步開發 `src/animals/shiba/`（捲尾與垂耳骨架、赤柴／黑柴毛色）。
   - `worker-ui`：同步在 `src/ui/panel.rs` 新增「動物種類切換頁籤」。
   - `verifier`：等三位開發完成後，統一執行快照測試、逐一檢查各角度外觀與動作邊界，確認無破圖後回報合併。

2. **平行開發 Apple macOS 移植 ＋ Windows 新功能**：
   - `worker-macos`：實作 `src/platform/macos.rs`（`NSWindow`、`NSStatusBar`、`CGEventTap`）與 GitHub Actions `macos-latest` 自動建置流程。
   - `worker-audio`：同步實作跨平台音效開關與 `IAudioEndpointVolumeCallback` 音量事件（移除 `WH_KEYBOARD_LL`）。
   - `auditor`：負責審查權限需求、CPU／記憶體佔用與程式碼安全性。
