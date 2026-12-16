# PrintSample

PrintSample 是 Windows x64 上的 SOLIDWORKS 零件轉檔與 3D 列印工具。可預覽 `.SLDPRT`、批次匯出 STEP 和 3MF，也能在切片完成後自動開啟 OrcaSlicer 的預覽。

## 下載與使用

從 [GitHub Releases](https://github.com/tysonyu0304/PrintSample/releases/latest) 下載 `PrintSample.exe`。已解壓舊版免安裝包的使用者，可直接用新版執行檔替換舊檔，並保留旁邊的 `FreeCAD` 和 `SolidWorksImport` 資料夾。

1. 開啟 `PrintSample.exe`，拖入一個或多個 `.SLDPRT`。點檔名會自動載入預覽。
2. 選擇 **SOLIDWORKS** 或 **FreeCAD** 引擎。FreeCAD 模式需要 FreeCAD 與 SolidWorks Import 外掛，可在程式中設定兩者路徑。
3. 勾選零件並按 **匯出勾選**，或選取單一零件後按 **一鍵切片並預覽**。一鍵切片需要另外準備 OrcaSlicer 2.5.4 或更新版本，以及機型、列印流程和線材預設。

有 SOLIDWORKS 的電腦也可從左上角 **PrintSample 選單**安裝、更新或移除外掛。關閉 SOLIDWORKS 後操作，並依 Windows 提示確認管理員權限。

## 原始碼與建置

- [`PrintSample/`](PrintSample/) 是 Rust 桌面程式。請見[桌面版建置說明](PrintSample/README.md)，包含 Windows x64、Rust MSVC 工具鏈、Visual Studio C# 編譯器和外掛安裝包的設定。
- [`PrintSampleOrca/`](PrintSampleOrca/) 是 SOLIDWORKS 外掛與 OrcaSlicer 啟動器。請見[外掛建置與安裝說明](PrintSampleOrca/README.md)。

## v0.2.2

修正 FreeCAD 重建分割邊時，環面圓角可能裁切到錯誤區域的問題。以實際零件驗證保留底部 R3 圓角，並用 FreeCAD 匯出封閉的 3MF。
