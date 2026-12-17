using System;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Windows.Forms;
using Environment = System.Environment;
using SolidWorks.Interop.sldworks;
using SolidWorks.Interop.swpublished;
using SolidWorks.Interop.swconst;

[assembly: ComVisible(false)]
[assembly: AssemblyTitle("PrintSample for SOLIDWORKS")]
[assembly: AssemblyVersion("1.0.0.0")]
[assembly: AssemblyFileVersion("1.1.2.0")]

namespace PrintSampleOrca
{
    [ComVisible(true)]
    [Guid("002EE1FB-AC89-472F-890A-43D25A6BC4F3")]
    [InterfaceType(ComInterfaceType.InterfaceIsIDispatch)]
    public interface IOrcaCommands
    {
        [DispId(1)] void SendToOrca();
        [DispId(2)] int CanSendToOrca();
        [DispId(3)] void ChooseOrca();
        [DispId(4)] void SlicePart();
        [DispId(5)] void ChooseSlicePresets();
    }

    [ComVisible(true)]
    [Guid("F5BC3FA5-F366-4C2A-BB91-10116B25D69D")]
    [ProgId("PrintSampleOrca.SolidWorksAddIn")]
    [ClassInterface(ClassInterfaceType.None)]
    [ComDefaultInterface(typeof(IOrcaCommands))]
    public sealed class OrcaAddIn : ISwAddin, IOrcaCommands
    {
        private const string Title = "PrintSample";
        private const int GroupId = 79130;
        private const int SendId = 79131;
        private const int SetupId = 79132;
        private const int SliceId = 79133;
        private const int PresetsId = 79134;
        private const int Part = (int)swDocumentTypes_e.swDocPART;

        private static readonly string InstallFolder = Path.GetDirectoryName(typeof(OrcaAddIn).Assembly.Location);
        private static readonly string DataFolder = Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "PrintSampleOrca");
        private static readonly string ConfigPath = Path.Combine(DataFolder, "OrcaSlicer.txt");
        private static readonly string SliceConfig = Path.Combine(DataFolder, "SlicePresets.txt");

        private ISldWorks application;
        private ICommandManager manager;
        private bool working;
        private Timer launcherTimer;
        private Process launcher;
        private Stopwatch launchElapsed;
        private string exportedModel;
        private string jobSlicer;
        private int exportWarnings;
        private bool slicing;

        public bool ConnectToSW(object thisSw, int cookie)
        {
            application = (ISldWorks)thisSw;
            try
            {
                if (!application.SetAddinCallbackInfo2(0, this, cookie))
                    throw new InvalidOperationException("SOLIDWORKS 無法設定工具列回呼。");
                manager = application.GetCommandManager(cookie);
                AddCommands();
                return true;
            }
            catch (Exception error)
            {
                try { manager?.RemoveCommandGroup2(GroupId, true); }
                catch (COMException) { }
                ShowError(error);
                return false;
            }
        }

        public bool DisconnectFromSW()
        {
            StopLauncherMonitor();
            // Keep the CommandManager customization for the next SOLIDWORKS session.
            try { manager?.RemoveCommandGroup2(GroupId, true); }
            catch (COMException) { }
            manager = null;
            application = null;
            return true;
        }

        private void AddCommands()
        {
            int error = 0;
            int[] expected = { SendId, SetupId, SliceId, PresetsId };
            bool hadGroup = manager.GetGroupDataFromRegistry(GroupId, out var stored);
            var ids = stored as int[];
            bool rebuildTab = !hadGroup || ids == null || !expected.SequenceEqual(ids.OrderBy(id => id));
            ICommandGroup group = manager.CreateCommandGroup2(GroupId, Title,
                "在 OrcaSlicer 開啟或切片目前零件", "PrintSample", -1, hadGroup && rebuildTab, ref error);
            if (group == null || error != (int)swCreateCommandGroupErrors.swCreateCommandGroup_Success)
                throw new InvalidOperationException("SOLIDWORKS 無法建立 PrintSample 命令群組。代碼 " + error);

            int[] sizes = { 20, 32, 40, 64, 96, 128 };
            group.MainIconList = Array.ConvertAll(sizes, size => Path.Combine(InstallFolder, "Icons", "Main_" + size + ".png"));
            group.IconList = Array.ConvertAll(sizes, size => Path.Combine(InstallFolder, "Icons", "Commands_" + size + ".png"));
            int menu = (int)swCommandItemType_e.swMenuItem;
            int toolbar = (int)swCommandItemType_e.swToolbarItem;
            int send = group.AddCommandItem2("送到 OrcaSlicer", -1,
                "將目前零件的組態匯出為 3MF，並在 OrcaSlicer 開啟", "送到 OrcaSlicer",
                0, nameof(SendToOrca), nameof(CanSendToOrca), SendId, menu | toolbar);
            int setup = group.AddCommandItem2("設定 OrcaSlicer 路徑", -1,
                "選擇 OrcaSlicer 應用程式", "設定 OrcaSlicer 路徑",
                1, nameof(ChooseOrca), "", SetupId, menu | toolbar);
            int slice = group.AddCommandItem2("一鍵切片", -1,
                "使用已儲存的印表機、流程與線材預設切片", "一鍵切片",
                2, nameof(SlicePart), nameof(CanSendToOrca), SliceId, menu | toolbar);
            int presets = group.AddCommandItem2("切片預設", -1,
                "設定印表機、列印流程與線材", "切片預設",
                1, nameof(ChooseSlicePresets), "", PresetsId, menu | toolbar);
            group.HasToolbar = true;
            group.HasMenu = true;
            if (send < 0 || setup < 0 || slice < 0 || presets < 0 || !group.Activate())
                throw new InvalidOperationException("SOLIDWORKS 無法啟用 PrintSample 命令。");

            int[] commands = { group.get_CommandID(slice), group.get_CommandID(presets),
                group.get_CommandID(send), group.get_CommandID(setup) };
            int text = (int)swCommandTabButtonTextDisplay_e.swCommandTabButton_TextBelow;
            int[] styles = { text, text, text, text };
            CommandTab existing = manager.GetCommandTab(Part, Title);
            bool visible = true;
            bool active = false;
            if (existing != null)
            {
                if (!rebuildTab && existing.CommandTabBoxes() is object[] boxes && boxes.Length == 1 &&
                    boxes[0] is ICommandTabBox box &&
                    box.GetCommands(out var oldCommands, out var oldStyles) == commands.Length &&
                    oldCommands is int[] commandIds && commands.SequenceEqual(commandIds) &&
                    oldStyles is int[] textStyles && styles.SequenceEqual(textStyles)) return;
                visible = existing.Visible;
                active = existing.Active;
                if (!manager.RemoveCommandTab(existing))
                    throw new InvalidOperationException("SOLIDWORKS 無法更新 PrintSample 頁籤。");
            }
            ICommandTab tab = manager.AddCommandTab(Part, Title);
            if (tab == null)
                throw new InvalidOperationException("SOLIDWORKS 無法新增 PrintSample 零件頁籤。");
            if (!tab.AddCommandTabBox().AddCommands(commands, styles))
            {
                manager.RemoveCommandTab((CommandTab)tab);
                throw new InvalidOperationException("SOLIDWORKS 無法加入 PrintSample 頁籤的按鈕。");
            }
            if (existing != null)
            {
                tab.Visible = visible;
                if (visible && active) tab.Active = true;
            }
        }

        public int CanSendToOrca()
        {
            if (working || application == null) return 0;
            try { return application.ActiveDoc is IPartDoc ? 1 : 0; }
            catch (COMException) { return 0; }
        }

        public void ChooseOrca()
        {
            if (working) return;
            try { PickOrca(); }
            catch (Exception error) { ShowError(error); }
        }

        public void SendToOrca()
        {
            StartJob(false);
        }

        public void SlicePart()
        {
            StartJob(true);
        }

        public void ChooseSlicePresets()
        {
            if (working) return;
            try
            {
                string orca = FindOrca() ?? PickOrca();
                if (orca != null) PickSlicePresets(orca);
            }
            catch (Exception error) { ShowError(error); }
        }

        private SlicePresets PickSlicePresets(string orca)
        {
            var presets = SlicePresets.Choose(Owner(), orca, SlicePresets.Load(SliceConfig, orca));
            if (presets != null)
            {
                presets.Save(SliceConfig);
                Status("PrintSample：已記住切片預設。");
            }
            return presets;
        }

        private void StartJob(bool slice)
        {
            if (CanSendToOrca() == 0) return;
            working = true;
            string model = null;
            try
            {
                string orca = FindOrca() ?? PickOrca();
                if (orca == null) return;
                SlicePresets presets = slice ? SlicePresets.Load(SliceConfig, orca) ?? PickSlicePresets(orca) : null;
                if (slice && presets == null) return;
                IModelDoc2 document = application.ActiveDoc as IModelDoc2;
                IPartDoc part = document as IPartDoc;
                if (part == null) throw new InvalidOperationException("請先開啟一個 SOLIDWORKS 零件。");
                var bodies = part.GetBodies2((int)swBodyType_e.swSolidBody, true) as Array;
                if (bodies == null || bodies.Length == 0)
                    throw new InvalidOperationException("目前組態沒有可見的實體可匯出。");

                string configuration = document.ConfigurationManager.ActiveConfiguration.Name;
                string name = document.GetPathName();
                string stem = String.IsNullOrEmpty(name) ? document.GetTitle() : Path.GetFileNameWithoutExtension(name);
                string folder = Path.Combine(DataFolder, "Jobs", Guid.NewGuid().ToString("N"));
                Directory.CreateDirectory(folder);
                model = Path.Combine(folder, CleanName(stem + " - " + configuration) + ".3mf");
                presets?.WriteJob(folder);
                Status("PrintSample：正在匯出 3MF…");
                int warnings = Export3mf(application, document, model);
                launcher = slice ? StartLauncherProcess(orca, model, true) : StartOrcaLauncher(orca, model);
                slicing = slice;
                exportedModel = model;
                jobSlicer = orca;
                exportWarnings = warnings;
                launchElapsed = Stopwatch.StartNew();
                launcherTimer = new Timer { Interval = 300 };
                launcherTimer.Tick += CheckLauncher;
                launcherTimer.Start();
                Status(slice ? "PrintSample：OrcaSlicer 正在背景切片…" :
                    "PrintSample：3MF 已匯出，正在啟動 OrcaSlicer。");
            }
            catch (Exception error)
            {
                StopLauncherMonitor();
                string location = File.Exists(model) ? "\n3MF 位置：" + model : "";
                ShowError(new InvalidOperationException(error.Message + location, error));
                Status("PrintSample：處理中斷。");
            }
            finally
            {
                working = launcher != null;
            }
        }

        internal static int Export3mf(ISldWorks app, IModelDoc2 doc, string filename)
        {
            int unit = (int)swUserPreferenceIntegerValue_e.swExportStlUnits;
            int preview = (int)swUserPreferenceToggle_e.swSTLPreview;
            int info = (int)swUserPreferenceToggle_e.sw3MFShowInfoOnSave;
            int oldUnit = app.GetUserPreferenceIntegerValue(unit);
            bool oldPreview = app.GetUserPreferenceToggle(preview);
            bool oldInfo = app.GetUserPreferenceToggle(info);
            ISelectionMgr selection = (ISelectionMgr)doc.SelectionManager;
            selection.SuspendSelectionList();
            try
            {
                app.SetUserPreferenceIntegerValue(unit, (int)swLengthUnit_e.swMM);
                app.SetUserPreferenceToggle(preview, false);
                app.SetUserPreferenceToggle(info, false);
                if (app.GetUserPreferenceIntegerValue(unit) != (int)swLengthUnit_e.swMM ||
                    app.GetUserPreferenceToggle(preview) || app.GetUserPreferenceToggle(info))
                    throw new InvalidOperationException("SOLIDWORKS 無法套用 3MF 匯出選項。");
                int errors = 0, warnings = 0;
                bool saved = doc.Extension.SaveAs3(filename, (int)swSaveAsVersion_e.swSaveAsCurrentVersion,
                    (int)(swSaveAsOptions_e.swSaveAsOptions_Silent | swSaveAsOptions_e.swSaveAsOptions_Copy),
                    null, null, ref errors, ref warnings);
                if (!saved || errors != 0 || !File.Exists(filename))
                    throw new IOException("SOLIDWORKS 無法匯出 3MF。代碼 0x" + errors.ToString("X"));
                return warnings;
            }
            finally
            {
                try
                {
                    app.SetUserPreferenceIntegerValue(unit, oldUnit);
                    app.SetUserPreferenceToggle(preview, oldPreview);
                    app.SetUserPreferenceToggle(info, oldInfo);
                }
                finally { selection.ResumeSelectionList2(false); }
            }
        }

        private static string CleanName(string name)
        {
            foreach (char character in Path.GetInvalidFileNameChars())
                name = name.Replace(character, '_');
            if (name.Length > 72)
            {
                int limit = Char.IsHighSurrogate(name[71]) ? 71 : 72;
                name = name.Substring(0, limit);
            }
            return "SW " + name.Trim().TrimEnd('.');
        }

        private static string FindOrca()
        {
            if (File.Exists(ConfigPath))
            {
                string custom = File.ReadAllText(ConfigPath).Trim();
                if (File.Exists(custom)) return custom;
            }
            string standard = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles),
                "OrcaSlicer", "orca-slicer.exe");
            return File.Exists(standard) ? standard : null;
        }

        private string PickOrca()
        {
            using (OpenFileDialog picker = new OpenFileDialog())
            {
                picker.Title = "選擇 OrcaSlicer 的 orca-slicer.exe";
                picker.Filter = "OrcaSlicer|orca-slicer.exe;OrcaSlicer.exe|執行檔|*.exe";
                picker.CheckFileExists = true;
                picker.Multiselect = false;
                if (picker.ShowDialog(Owner()) != DialogResult.OK) return null;
                Directory.CreateDirectory(DataFolder);
                File.WriteAllText(ConfigPath, picker.FileName);
                Status("PrintSample：已記住 OrcaSlicer 路徑。");
                return picker.FileName;
            }
        }

        private static Process StartOrcaLauncher(string orca, string model)
        {
            return StartLauncherProcess(orca, model, false);
        }

        private static Process StartLauncherProcess(string orca, string model, bool slice)
        {
            // Redirected pipes may be inherited by OrcaSlicer, whose GUI stays open.
            // Starting the helper must return to the SOLIDWORKS command loop immediately.
            var start = new ProcessStartInfo(Path.Combine(InstallFolder, "OrcaLauncher.exe"),
                (slice ? "--slice " : "") + "\"" + orca + "\" \"" + model + "\"")
            {
                UseShellExecute = false,
                CreateNoWindow = true
            };
            return Process.Start(start) ?? throw new IOException("無法啟動 OrcaSlicer 啟動器。");
        }

        private void CheckLauncher(object sender, EventArgs args)
        {
            try
            {
                bool finished = launcher.HasExited;
                if (!finished && (slicing || launchElapsed.Elapsed < TimeSpan.FromSeconds(5)))
                    return;

                launcherTimer.Stop();
                if (finished && launcher.ExitCode != 0)
                {
                    string errorFile = Path.Combine(Path.GetDirectoryName(exportedModel), "launch-error.txt");
                    string detail = File.Exists(errorFile) ? File.ReadAllText(errorFile).Trim() : "";
                    string message = slicing ? "OrcaSlicer 切片失敗。請確認使用 2.5.4 或更新版本，並查看 slice.log。" :
                        "3MF 已匯出，但無法啟動 OrcaSlicer。";
                    Status("PrintSample：" + message);
                    ShowError(new IOException(message + "\n" + detail + "\n3MF 位置：" + exportedModel));
                }
                else if (slicing)
                {
                    string result = SlicePreview.VerifySlice(exportedModel);
                    exportedModel = result;
                    string profile = SlicePresets.PreviewDataDirectory(Path.GetDirectoryName(result), false);
                    using (SlicePreview.Open(jobSlicer, result, profile)) { }
                    string message = "切片完成，正在開啟 OrcaSlicer 預覽。";
                    if (exportWarnings != 0)
                        message += " 匯出警告 0x" + exportWarnings.ToString("X") + "，請確認模型。";
                    Status("PrintSample：" + message);
                }
                else
                {
                    string message = finished ? "已將 3MF 交給 OrcaSlicer。" : "3MF 已匯出，OrcaSlicer 仍在啟動。";
                    if (exportWarnings != 0)
                        message += " 匯出警告 0x" + exportWarnings.ToString("X") + "，請在切片前確認模型。";
                    Status("PrintSample：" + message);
                }
            }
            catch (Exception error)
            {
                Status("PrintSample：" + error.Message);
                if (slicing)
                    ShowError(new IOException(error.Message + "\n3MF 位置：" + exportedModel));
            }
            StopLauncherMonitor();
        }

        private void StopLauncherMonitor()
        {
            launcherTimer?.Dispose();
            launcherTimer = null;
            launcher?.Dispose();
            launcher = null;
            exportedModel = null;
            jobSlicer = null;
            slicing = false;
            working = false;
        }

        private IWin32Window Owner()
        {
            IFrame frame = application.Frame() as IFrame;
            return frame == null ? null : new WindowOwner(frame.GetHWndx64());
        }

        private void Status(string text)
        {
            try { (application?.Frame() as IFrame)?.SetStatusBarText(text); }
            catch (COMException) { }
        }

        private void ShowError(Exception error)
        {
            application?.SendMsgToUser2("PrintSample\n\n" + error.Message,
                (int)swMessageBoxIcon_e.swMbWarning, (int)swMessageBoxBtn_e.swMbOk);
        }

        private sealed class WindowOwner : IWin32Window
        {
            public IntPtr Handle { get; private set; }
            public WindowOwner(long handle) { Handle = new IntPtr(handle); }
        }
    }
}
