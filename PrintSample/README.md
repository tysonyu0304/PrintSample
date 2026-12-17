# PrintSample 0.2.4

Windows x64 桌面程式。可將多個 SOLIDWORKS 零件檔（.SLDPRT）批次轉成 STEP、3MF，或同時產生兩種格式。加入或切換零件時會自動載入 3D 預覽。檔案全程在本機處理。

0.2.2 修正 FreeCAD 匯入時，圓角的分割邊可能改變環面裁切範圍的問題。已用 Restrictor 零件驗證 R3 圓角和封閉 3MF。

0.2.3 在 FreeCAD 無法產生封閉實體時，會檢查零件是否已內附封閉的顯示網格。如果網格通過封閉性與自交檢查，且範圍與匯入結果吻合，預覽與 3MF 可沿用此網格。精細度取決於原始 `.SLDPRT` 的儲存設定。STEP 仍使用 CAD 曲面。

## 快速開始

1. 開啟 `PrintSample.exe`，新增或拖入一個以上的 `.SLDPRT`。
2. 選擇轉檔引擎。有授權的 SOLIDWORKS 時可直接用原生引擎，也可使用免安裝包附帶的 FreeCAD。
3. 在清單左側勾選要匯出的零件，選擇 **3MF**、**STEP** 或 **兩種**，再按 **匯出勾選**。點檔名可切換預覽，存檔後可按 **重新整理** 重讀模型。右側的 **×** 可將單一零件移出清單，原始檔仍在原位。
4. 預設把輸出放在每個來源檔旁。也可指定共同的輸出資料夾。若目標已存在，清單會標記該項並保留既有檔案。

## 從 PrintSample 管理 SOLIDWORKS 外掛

先儲存零件並關閉 SOLIDWORKS。開啟左上角 **PrintSample** 選單，選 **安裝／更新 SOLIDWORKS 外掛**，再允許 Windows 的管理員權限要求。完成後開啟 SOLIDWORKS，從 **工具 → 增益集** 啟用 **PrintSample for OrcaSlicer**。

要解除安裝時，關閉 SOLIDWORKS 後，從同一個選單選 **移除 SOLIDWORKS 外掛**，並確認 Windows 的管理員權限要求。已匯出的檔案和切片預設會保留。

## 在沒有 SOLIDWORKS 的 Windows 電腦上使用

完整解壓縮 `PrintSample-Portable.zip`，再從解壓後的資料夾開啟 `PrintSample.exe`。第一次使用會預設選擇 **FreeCAD**。程式會自動找到旁邊的 `FreeCAD` 和 `SolidWorksImport` 資料夾，可以直接拖入零件轉檔。搬到另一台電腦時請一起複製這兩個資料夾。若已使用過 PrintSample，程式會沿用原先選的引擎，可在右側切換為 **FreeCAD**。

只使用單獨的 `PrintSample.exe` 時，可以手動設定自己的 FreeCAD 和外掛。

1. 下載 [FreeCAD Windows 64-bit](https://www.freecad.org/download/)；免安裝版解壓縮即可。本程式測試的是 FreeCAD 26.3。
2. 下載並解壓縮 [SolidWorks Import 外掛](https://github.com/djbarrow/freecad_solidworks_plugin)。在該頁按 **Code → Download ZIP**。程式會直接呼叫解壓後的外掛。
3. 開啟 PrintSample，選擇 **FreeCAD**，指定 FreeCAD 目錄下的 `bin\python.exe`，以及外掛目錄下的 `sw2fc\convert.py`。這兩個路徑第一次設定後會記住。
4. 照常新增零件、選格式和匯出。轉檔時不必先啟動 FreeCAD。

## 一鍵切片並預覽

若想先確認模型，選取零件後按 **在 OrcaSlicer 預覽**。程式會匯出一般 3MF，開啟 OrcaSlicer 的準備頁，供手動調整與切片。

**一鍵切片用列印板**可指定板材，例如紋理 PEI 板。設定會記住，並傳給背景切片。使用單純預覽時，可在 OrcaSlicer 的準備頁選板。

1. 安裝 [OrcaSlicer 2.5.4 或更新版本](https://github.com/OrcaSlicer/OrcaSlicer/releases)。使用免安裝版時，在程式裡按 **選擇 OrcaSlicer** 指向它的 `orca-slicer.exe`。
2. 在零件清單選取要切片的零件，按 **一鍵切片並預覽**。首次可選切片預設，已在 SOLIDWORKS 外掛儲存的設定會直接沿用。新版 OrcaSlicer 若只提供封裝預設，可選擇完整的機型、流程和單線材 JSON，或沿用原先儲存的預設。
3. 程式使用選取的 CAD 引擎匯出 3MF，由 OrcaSlicer 在背景切片。完成後自動開啟 `.gcode.3mf` 的預覽。原始 3MF、切片檔及切片記錄可從該零件的輸出結果開啟，儲存在 `%LOCALAPPDATA%\PrintSampleOrca\Jobs`。

### 轉檔注意事項

- SOLIDWORKS 引擎使用零件的作用中組態，以及 SOLIDWORKS 的匯出設定。3MF 固定以毫米匯出。有未儲存的編輯時，先在 SOLIDWORKS 儲存再重試。若 SOLIDWORKS 啟動時出現授權或其他對話框，先處理該對話框。 [SOLIDWORKS 3MF 匯出選項](https://help.solidworks.com/2023/english/SolidWorks/sldworks/HIDD_STL.htm)
- FreeCAD 引擎使用外掛能讀取的預設組態。外掛支援 2011 年起的 SLDPRT，遇到部分複雜曲面仍可能重建失敗。有重建失敗的面時，程式會停止匯出。3MF 需要封閉實體，以毫米匯出，曲面網格化偏差設定為 0.05 mm。 [SolidWorks Import 支援範圍](https://github.com/djbarrow/freecad_solidworks_plugin#limitations)
- STEP 適合保留實體與曲面供 CAD 使用。3MF 可用 OrcaSlicer 等切片軟體開啟，並在切片時選擇印表機、材料與方向。

## 從原始碼建置

使用 Windows x64、Rust stable 的 MSVC 工具鏈，以及 Visual Studio 的 Desktop development with C++ 工作負載。在原始碼目錄把 `PRINTSAMPLE_CSC` 指向 Visual Studio 的 Roslyn C# 編譯器後執行：

```powershell
$env:PRINTSAMPLE_CSC = 'C:\path\to\Roslyn\csc.exe'
$env:PRINTSAMPLE_SW_ADDIN_ZIP = 'C:\path\to\PrintSample-OrcaSlicer-SOLIDWORKS.zip'
cargo build --release --locked
```

`PRINTSAMPLE_SW_ADDIN_ZIP` 指向外掛的安裝 ZIP。若不指定這個路徑，程式仍可建置，外掛管理選單項目會停用。

執行檔位於 `target\release\printsample.exe`。SOLIDWORKS 橋接、FreeCAD 轉檔腳本與 OrcaSlicer 啟動器會內嵌於執行檔。若要組成免安裝包，把官方 FreeCAD 發行版解壓到 `FreeCAD`，並把外掛原始碼解壓到 `SolidWorksImport`。兩個資料夾都要放在執行檔旁邊。

## 免安裝包內的第三方元件

- FreeCAD 26.3 Windows x64。[官方 Windows 發行版和原始碼](https://github.com/FreeCAD/FreeCAD/releases/tag/26.3)。授權及函式庫清單在 `FreeCAD/doc`。
- SolidWorks Import，LGPL-2.1-or-later。[隨附版本的原始碼](https://github.com/djbarrow/freecad_solidworks_plugin/tree/01b766640315b3b172d5f53a072e4bb285c36636)。授權在 `SolidWorksImport/LICENSE`。
