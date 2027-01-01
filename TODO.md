# にゃんタッチ (NyanTouch) 開發路線圖與待辦清單（TODO）

> 本清單追蹤 **にゃんタッチ (NyanTouch)** 在架構擴充、多平台支援、動態互動、外觀深度客製化與更多桌面動物夥伴的開發進度。

---

## 🏗️ 模組化架構與程式碼重構（已完成）

- [x] **動物角色骨架與狀態抽離**：建立共用 `CompanionSpecies` Trait 與 `SpeciesKind` 列舉，將 `src/cat.rs` 拆分至 `src/species/cat/`、`src/species/shark/`、`src/species/red_panda/`、`src/species/sparrow/`，讓平台事件迴圈以多型統一驅動所有桌面夥伴。
- [x] **渲染與特效模組拆解**：拆分為 `src/render/mod.rs`（三層深度遮擋合成與絲絨／羊毛氈質地後處理）、`src/render/sdf.rs`、`src/render/shadow.rs`、`src/render/coats.rs`（3D 曲面貼合條紋與斑紋）與 `src/render/face_fx.rs`。
- [x] **零 `WH_KEYBOARD_LL` 鍵盤鉤子架構**：以 Windows Core Audio（`IAudioEndpointVolumeCallback`）取代全域鍵盤鉤子，零鍵盤監聽即可偵測系統音量變化，徹底消除防毒軟體啟發式誤報。

---

## 🍎 跨平台支援（macOS）

- [x] **平台抽象層（`src/platform/`）**：將 Win32 實作移至 `src/platform/windows.rs`，並以原生 Cocoa / AppKit + CoreGraphics + CoreAudio 實作 `src/platform/macos.rs`（無任何額外第三方 GUI 依賴）。
- [x] **macOS 原生透明浮層與選單列整合**：`NSWindow` 透明穿透視窗、選單列 `NSStatusItem` 圖示、`CGEventTap`／全域輸入事件與本機設定檔持久化（`~/Library/Application Support/NyanTouch/settings.ini`）。
- [x] **GitHub Actions 自動跨平台建置與封裝**：`.github/workflows/release.yml` 推送 tag 即自動建置 Windows `.exe` 與 macOS Universal `.dmg`。
- [ ] **macOS 實機體驗微調與簽章**：Apple Silicon / Intel 實機驗證 Accessibility 權限引導與後續 Developer ID 公證（Notarization）。

---

## ✨ 體驗、動態互動與視覺引擎升級

- [x] **高速急煞折返爪痕與揚塵**：高速奔跑急折返（> 115°）時觸發四腳煞車線與揚塵特效。
- [x] **垂直急升跳躍撲抓游標（含超高目標蓄力扭屁股）**：高度自適應拋物線撲跳，直接躍向游標所在位置。
- [x] **拖曳互動雙模式**：支援「推滾毛線球」與「臀部領先倒退抓厚紙板（附世界座標鎖定飛濺紙屑）」。
- [x] **三語系下拉介面（繁中 / EN / 日本語）**與 **F9 全域快捷鍵**、**可拖曳設定面板**、**點擊 `%` 鍵盤輸入 20%–1500% 動態畫布大小**。
- [x] **外溢式圓盤造型選單（Pie-Wedge Radial Menu）**：點擊／按住拖放 60 FPS 彈性彈出切換各物種造型。
- [x] **選配內嵌真實動物音效（預設靜音）**：零外部音檔依賴，內嵌 Freesound CC0 真實貓咪喵聲與降噪呼嚕聲、24 段球雀專屬隨機鳥鳴（8 種鳥各獨佔 3 段，起音 `< 7 ms` 零延遲），支援一鍵開關與自動記憶。
- [x] **設定面板新增 Feedback 問卷按鈕**：可從面板直接開啟社群回饋與票選問卷。
- [x] **智慧睡眠省電節流**：睡覺前 **60 秒** 維持絲滑 60 FPS（讓浮動 `Zzz` 完全不卡頓），滿 1 分鐘後自動降為 50 ms（~20 FPS）並釋放高解析度計時器。
- [x] **三層 3D 實體深度遮擋（頭／軀幹／尾巴）＋ 3D 曲面包裹條紋**：徹底根治背面視角尾巴透視重疊與橘貓木條感條紋問題。
- [x] **可自由疊加的毛髮質地開關**：在「外觀調色」分頁提供 **貼紙外框**、**絲絨柔光（預設開啟）**、**羊毛氈** 三個可自由單獨或同時啟用的質地開關。
- [x] **透明空心貓眼與異色瞳**：移除空心眼預設黑底（透出毛色只留金框），支援「橢圓／正圓 × 空心／實心」四組合與左右眼獨立調色。

---

## 🐾 桌面動物角色與造型庫

### 🐱 貓咪（6 款造型）
- [x] 黑貓（Black）、橘貓（Orange，升級 3D 曲面條紋）、**豹貓（Bengal，取代白貓，雙色玫瑰紋＋額頭 M 紋＋環尾）**、**三花貓（Calico，八字白臉＋橘黑背鞍＋花尾）**、銀虎斑緬因貓、紅棕緬因貓。
- [ ] **緬因貓 3D 毛髮質感升級**：奶油胸毛流蘇、耳尖猞猁毛簇、方形口鼻與 60 FPS 絲滑算繪。
- [ ] **暹羅貓（Siamese）**：重點色耳鼻尾與冰藍眼造型。

### 🦈 鯊魚與虎鯨（4 款造型）
- [x] **雙髻鯊（Hammerhead）升級**：圓潤卡通雙髻頭＋高聳鐮刀背鰭＋超長飄逸上尾鰭。
- [x] **鯨鯊（Whale Shark）升級**：寬扁方正大頭＋寬展胸鰭＋修長後段身形＋滿身星空圓點與淡網格。
- [x] **殺人鯨（Orca）鯨豚化升級**：經典黑白眼斑、高背鰭、銀灰馬鞍斑，**90° 水平左右對稱尾鰭與上下鯨豚泳姿**。
- [x] **15 節軟骨脊椎柔韌轉彎 ＋ 高速潛水疾跑（`FastSwim`）與動態水花（B1）**。
- [x] **滾輪頭部先行漸進翻滾（Head-First Barrel Roll）**：由頭部率先啟動扭轉，再順著脊椎與尾鰭波浪式跟進翻身。
- [x] **鯊魚點擊無跳躍直衝撲咬游標（Dash & Bite, C1）＋ 加寬真實鯊魚大口與俯視遮蔽修復**。
- [x] **鯊魚疾跑消除平移感 ＋ 回到游標零震盪修復**：22° 等角透視對齊轉向、世界座標非對稱水花與 3D 朝向對齊破浪波前、入彎減速深弧壓彎、半圈優雅收尾弧線防震盪。
- [x] **鯊魚加大待機巡弋範圍**：將 `DorsalCruise` 改為 ~2 身長內隨機左右 S 型／8 字有機巡邏。
- [ ] **經典藍鯊（大青鯊 *Prionace glauca*）頭型與長鐮刀胸鰭精修**。
- [x] **鯊魚與虎鯨逐像素 3D Z-Buffer 深度渲染升級**：新增 `src/species/shark/render/surface3d.rs`（含鰭片深度遮蔽面罩與無損 SDF 剪枝加速），徹底解決胸鰭／360° 翻滾／鯨鯊點點／虎鯨斑紋重疊透視問題。
- [ ] Decrease the swing frequency of the tail: make the sharks swim more effortlessly like in the reality.

### 🐼 小熊貓（Red Panda）
- [x] 雙足站立威嚇、滾輪翻滾與蓬鬆環紋大尾捲尾入睡。
- [x] **小熊貓逐像素 3D Z-Buffer 深度渲染升級**：新增 `src/species/red_panda/surface3d.rs`，全部件（頭、白邊雙耳、紅棕背／深棕腹、四肢、14 節環紋大尾）逐像素 3D 深度競逐與臉部／舉爪遮蔽。

### 🐦 球雀（Plump Sparrow，8 款鳥類造型）
- [x] 樹麻雀、北長尾山雀、紅頭長尾山雀、灰藍山雀、紅耳鵯、家燕、大山雀、棕背伯勞。
- [x] **球雀拍翅飛行物理與視覺修復**：將目前 18–24 Hz（在 60 FPS 下僅 2.5–3 幀造成嚴重頻閃卡頓）修正為流暢 **7–10 Hz 非對稱拍翅**，加入「下撲伸展／上收折肘」、手腕羽尖相位延遲與動態殘影扇面。

### 🗳️ 社群投票候選新夥伴（依 README 問卷結果陸續開發）
- [ ] **皮卡丘（Pikachu）**
- [ ] **耿鬼（Gengar）**
- [ ] **其他社群許願夥伴**
