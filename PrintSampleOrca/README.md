# PrintSample for OrcaSlicer 1.1.2

在 SOLIDWORKS 的零件環境把目前組態交給 OrcaSlicer。SOLIDWORKS 會產生毫米制 3MF，Rust 啟動器會用 OrcaSlicer 開啟模型。

## 安裝

1. 在 Windows x64 電腦安裝 SOLIDWORKS 2020 SP2 或更新版本，以及 [OrcaSlicer](https://github.com/OrcaSlicer/OrcaSlicer/releases)。外掛匯出 3MF 使用的 [SaveAs3 API](https://help.solidworks.com/2021/English/api/sldworksapi/SolidWorks.Interop.sldworks~SolidWorks.Interop.sldworks.IModelDocExtension~SaveAs3.html) 從 2020 SP2 開始提供。已在 SOLIDWORKS 2025 SP5 驗證 3MF 匯出及 OrcaSlicer 讀取。
2. 關閉 SOLIDWORKS。完整解壓縮此 ZIP，執行 `Install.cmd`。Windows 會要求管理員權限，以註冊 SOLIDWORKS 外掛。
3. 開啟 SOLIDWORKS，進入 **工具 → 增益集**（**Tools → Add-Ins**），啟用 **PrintSample for OrcaSlicer**。可勾右欄的啟動選項，讓之後開啟 SOLIDWORKS 時自動載入。
4. 開啟零件，在 CommandManager 切到 **PrintSample**，按 **送到 OrcaSlicer**。若看不到頁籤，可在 CommandManager 的頁籤列按右鍵顯示 PrintSample，也可從 PrintSample 選單執行。

已裝舊版時，關閉 SOLIDWORKS 後執行此版的 `Install.cmd` 就能更新。

1.1.2 將 PrintSample 頁籤的四個按鈕改為橫向排列、圖示在上、文字在下。實際圖示尺寸由 SOLIDWORKS 的 CommandManager 與 Windows 顯示縮放設定決定。

## 一鍵切片

1. 背景切片請使用 [OrcaSlicer 2.5.4 或更新版本](https://github.com/OrcaSlicer/OrcaSlicer/releases)。免安裝版也可用，先從 **設定 OrcaSlicer 路徑** 選擇解壓縮後的 `orca-slicer.exe`。
2. 在零件的 **PrintSample** 頁籤按 **一鍵切片**。第一次選擇 OrcaSlicer 內建的印表機／噴嘴、列印流程和單一線材。之後沿用上次儲存的選擇，需要變更時按 **切片預設**。
3. 外掛匯出目前組態，OrcaSlicer 在背景排盤與切片。完成後會自動開啟 `.gcode.3mf` 並顯示 **預覽**，可以直接查看已切好的路徑。若要調整列印設定再切片，可開啟同資料夾的原始 `.3mf`。

當 OrcaSlicer 設為「僅載入幾何資料」、「每次詢問」或「只允許單一執行個體」時，外掛會使用本次工作的獨立預覽設定開啟檔案。這個視窗使用切片檔內的設定，印表機連線請在平常使用的 OrcaSlicer 視窗操作。

切片是在本機執行。原始 3MF、切片檔與 `slice.log` 都位於 `%LOCALAPPDATA%\PrintSampleOrca\Jobs` 各次工作的資料夾。預設選擇器讀取 OrcaSlicer 內建或既有快取中的 JSON 預設，儲存後會備份所選組合供切片使用。若新版 OrcaSlicer 的內建預設已封裝，可沿用已儲存的切片預設，或依提示選擇 OrcaSlicer 匯出的完整機型、流程和單線材 JSON。需要多線材設定時，可用 **送到 OrcaSlicer** 進入切片軟體操作。 [OrcaSlicer 命令列說明](https://github.com/OrcaSlicer/OrcaSlicer/wiki/cli_mode)

## 列印流程

- 按鈕會匯出目前零件的作用中組態，包括當前可匯出的編輯，並用 OrcaSlicer 開啟。組合件、工程圖及沒有可見實體的組態無法透過此按鈕匯出。
- OrcaSlicer 若裝在其他位置，在 **設定 OrcaSlicer 路徑** 指向 `orca-slicer.exe`。找不到預設位置時，按下匯出也會詢問執行檔位置。
- 如果 OrcaSlicer 顯示「舊版 OrcaSlicer，僅載入幾何資料」，可在 **偏好設定 → 一般 → 專案 → 載入方式** 選 **僅載入幾何資料**。之後從 SOLIDWORKS 按 **送到 OrcaSlicer** 就能直接載入模型。這是 OrcaSlicer 的全域 3MF 載入設定。需要還原別人 3MF 專案內的列印設定時，可切回原先的載入方式。OrcaSlicer 2.4 已修正通用 CAD 3MF 的提示。 [OrcaSlicer 修正說明](https://github.com/OrcaSlicer/OrcaSlicer/pull/13403)
- 在 OrcaSlicer 確認印表機、材料、擺放方向和支撐，再切片並送印。印表機的連線與送印由 OrcaSlicer 處理。
- 每次匯出各用一個資料夾。可在 `%LOCALAPPDATA%\PrintSampleOrca\Jobs` 找到 3MF。原本的零件檔仍在原位。用同一個 ZIP 的 `Uninstall.cmd` 可移除外掛。

## 建置

用 Visual Studio 的 **x64 Native Tools** 終端，準備 Rust MSVC stable，以及 Visual Studio 的 Roslyn `csc.exe`。指定已安裝之 SOLIDWORKS 的 `api\redist`：

```powershell
.\Build.ps1 -ApiFolder 'C:\Program Files\SOLIDWORKS Corp\SOLIDWORKS\api\redist' -Csc 'C:\path\to\Roslyn\csc.exe'
```

建置結果位於 `package`。C# 實作 SOLIDWORKS 的 COM 增益集介面，Rust 驗證輸出的封裝格式並把路徑傳給 OrcaSlicer。Build.ps1 可用 `-StrongNameKey` 指定自行管理的 .NET 強式名稱金鑰。
