using System;
using System.Collections;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Web.Script.Serialization;
using System.Windows.Forms;

namespace PrintSampleOrca
{
    internal sealed class SlicePresets
    {
        private static JavaScriptSerializer Json()
        {
            return new JavaScriptSerializer { MaxJsonLength = 16 * 1024 * 1024 };
        }

        private static Dictionary<string, object> Read(string file)
        {
            return Json().Deserialize<Dictionary<string, object>>(File.ReadAllText(file));
        }

        private static string Field(Dictionary<string, object> json, string key)
        {
            return json.TryGetValue(key, out var value) ? Convert.ToString(value) : "";
        }

        internal sealed class Preset
        {
            internal readonly string FilePath;
            internal readonly string Name;
            internal readonly Dictionary<string, object> Data;

            internal Preset(string path)
            {
                FilePath = path;
                Data = Read(path);
                Name = Field(Data, "name");
            }

            internal bool CompatibleWith(Preset machine)
            {
                if (Data.TryGetValue("compatible_printers", out var value) && value is IEnumerable && !(value is string))
                {
                    var compatible = ((IEnumerable)value).Cast<object>().Select(Convert.ToString).ToArray();
                    if (compatible.Length > 0)
                        return compatible.Contains(machine.Name, StringComparer.Ordinal);
                }
                return String.IsNullOrWhiteSpace(Field(Data, "compatible_printers_condition"));
            }

            public override string ToString() { return Name; }
        }

        private readonly Preset machine;
        private readonly Preset process;
        private readonly Preset filament;

        private SlicePresets(Preset machine, Preset process, Preset filament)
        {
            this.machine = machine;
            this.process = process;
            this.filament = filament;
        }

        internal static SlicePresets Load(string path, string orca)
        {
            if (!File.Exists(path)) return null;
            string[] files = File.ReadAllLines(path);
            if (files.Length != 3) return null;
            var roots = ProfilesRoots(orca).Select(root => Path.GetFullPath(root) + Path.DirectorySeparatorChar).ToArray();
            if (files.Any(file => !File.Exists(file) ||
                !roots.Any(root => Path.GetFullPath(file).StartsWith(root, StringComparison.OrdinalIgnoreCase))))
            {
                string snapshot = SnapshotFolder(path);
                files = new[] { "machine", "process", "filament" }
                    .Select(kind => Path.Combine(snapshot, kind + ".json")).ToArray();
                if (files.Any(file => !File.Exists(file))) return null;
            }
            var machine = new Preset(files[0]);
            var process = new Preset(files[1]);
            var filament = new Preset(files[2]);
            if (Field(machine.Data, "type") != "machine" || Field(process.Data, "type") != "process" ||
                Field(filament.Data, "type") != "filament" ||
                !process.CompatibleWith(machine) || !filament.CompatibleWith(machine))
                return null;
            return new SlicePresets(machine, process, filament);
        }

        internal void Save(string path)
        {
            Directory.CreateDirectory(Path.GetDirectoryName(path));
            string snapshot = SnapshotFolder(path);
            Directory.CreateDirectory(snapshot);
            WriteJob(snapshot);
            File.WriteAllLines(path, new[] { machine.FilePath, process.FilePath, filament.FilePath });
        }

        private static string SnapshotFolder(string path)
        {
            return Path.Combine(Path.GetDirectoryName(path), "SavedSlicePresets");
        }

        internal void WriteJob(string folder, string plate = null)
        {
            Write(machine, "machine", "printer_settings_id", folder);
            Write(process, "process", "print_settings_id", folder, plate);
            Write(filament, "filament", "filament_settings_id", folder);
        }

        private static Dictionary<string, object> Resolve(Preset item, HashSet<string> seen)
        {
            if (!seen.Add(item.FilePath)) throw new IOException("切片預設的繼承設定成環。");
            string parent = Field(item.Data, "inherits");
            var result = new Dictionary<string, object>();
            if (!String.IsNullOrWhiteSpace(parent))
            {
                var file = Path.Combine(Path.GetDirectoryName(item.FilePath), parent + ".json");
                if (!File.Exists(file)) throw new IOException("找不到切片預設的上層檔案 " + parent);
                result = Resolve(new Preset(file), seen);
            }
            foreach (var entry in item.Data) result[entry.Key] = entry.Value;
            return result;
        }

        private static void Write(Preset item, string kind, string idKey, string folder, string plate = null)
        {
            var fields = Resolve(item, new HashSet<string>(StringComparer.OrdinalIgnoreCase));
            fields["inherits"] = "";
            fields[idKey] = kind == "filament" ? (object)new[] { item.Name } : item.Name;
            if (!String.IsNullOrEmpty(plate)) fields["curr_bed_type"] = plate;
            File.WriteAllText(Path.Combine(folder, kind + ".json"), Json().Serialize(fields));
        }

        private static IEnumerable<string> ProfilesRoots(string orca)
        {
            string installed = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles),
                "OrcaSlicer", "resources", "profiles");
            string cache = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),
                "OrcaSlicer", "system");
            return new[] { Path.Combine(Path.GetDirectoryName(orca), "resources", "profiles"), cache, installed }
                .Distinct(StringComparer.OrdinalIgnoreCase).Where(Directory.Exists);
        }

        private static IEnumerable<Preset> Available(string folder, string kind)
        {
            string category = Path.Combine(folder, kind);
            if (!Directory.Exists(category)) yield break;
            foreach (string file in Directory.EnumerateFiles(category, "*.json"))
            {
                var preset = new Preset(file);
                if (Field(preset.Data, "type") == kind &&
                    String.Equals(Field(preset.Data, "instantiation"), "true", StringComparison.OrdinalIgnoreCase) &&
                    !String.IsNullOrWhiteSpace(preset.Name))
                    yield return preset;
            }
        }

        private static Dictionary<string, object> ReadOrcaPreferences()
        {
            string appConfig = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),
                "OrcaSlicer", "OrcaSlicer.conf");
            if (!File.Exists(appConfig)) return null;
            try
            {
                string text = File.ReadAllText(appConfig);
                int end = text.IndexOf("\n#", StringComparison.Ordinal);
                if (end >= 0) text = text.Substring(0, end);
                return Json().Deserialize<Dictionary<string, object>>(text);
            }
            catch (Exception error) when (error is IOException || error is ArgumentException || error is InvalidOperationException)
            {
                return null;
            }
        }

        private static string CurrentMachine()
        {
            var config = ReadOrcaPreferences();
            return config != null && config.TryGetValue("presets", out var presets) &&
                presets is Dictionary<string, object> saved ? Field(saved, "machine") : "";
        }

        internal static string PreviewDataDirectory(string job, bool isolate)
        {
            var config = ReadOrcaPreferences();
            var app = config != null && config.TryGetValue("app", out var settings)
                ? settings as Dictionary<string, object> : null;
            string behaviour = app == null ? "" : Field(app, "project_load_behaviour");
            bool singleInstance = app != null && Boolean.TryParse(Field(app, "single_instance"), out var enabled) && enabled;
            if (!isolate && !singleInstance && (behaviour == "load_all" || behaviour == "ask_when_relevant"))
                return null;

            // Open as a sliced project without changing the user's global import behaviour or
            // replacing any project in a running single-instance OrcaSlicer session.
            string preview = Path.Combine(job, "preview-orca");
            Directory.CreateDirectory(preview);
            var preferences = new Dictionary<string, object>
            {
                ["app"] = new Dictionary<string, object>
                {
                    ["project_load_behaviour"] = "load_all",
                    ["single_instance"] = false,
                    ["show_splash_screen"] = false,
                    ["stealth_mode"] = true
                },
                ["firstguide"] = new Dictionary<string, object> { ["finish"] = true }
            };
            if (app != null && app.TryGetValue("language", out var language))
                ((Dictionary<string, object>)preferences["app"])["language"] = language;
            // Keep the enabled preset catalogue so Orca can recognize the project's printer
            // and filament. Printer connections and account data stay in the main profile.
            foreach (string key in new[] { "models", "filaments", "presets" })
                if (config != null && config.TryGetValue(key, out var selected))
                    preferences[key] = selected;
            File.WriteAllText(Path.Combine(preview, "OrcaSlicer.conf"), Json().Serialize(preferences));
            return preview;
        }

        internal static SlicePresets Choose(IWin32Window owner, string orca, SlicePresets previous)
        {
            var machines = ProfilesRoots(orca).SelectMany(Directory.EnumerateDirectories)
                .SelectMany(vendor => Available(vendor, "machine"))
                .GroupBy(item => item.Name, StringComparer.Ordinal).Select(group => group.First())
                .OrderBy(item => item.Name, StringComparer.CurrentCultureIgnoreCase).ToArray();
            if (machines.Length == 0) return ChooseJsonProfiles(owner, previous);

            using (var dialog = new Form
            {
                Text = "PrintSample 切片預設", Width = 545, Height = 330,
                StartPosition = FormStartPosition.CenterParent, FormBorderStyle = FormBorderStyle.FixedDialog,
                MinimizeBox = false, MaximizeBox = false, ShowInTaskbar = false,
                AutoScaleMode = AutoScaleMode.Dpi,
            })
            {
                var table = new TableLayoutPanel { Dock = DockStyle.Fill, ColumnCount = 2, RowCount = 5,
                    Padding = new Padding(16), AutoSize = true };
                table.ColumnStyles.Add(new ColumnStyle(SizeType.AutoSize));
                table.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
                dialog.Controls.Add(table);
                var machinePicker = AddPicker(table, "印表機／噴嘴", 0);
                var processPicker = AddPicker(table, "列印流程", 1);
                var filamentPicker = AddPicker(table, "線材", 2);
                var hint = new Label { AutoSize = true, MaximumSize = new System.Drawing.Size(460, 0),
                    Text = "選擇實際使用的機型、噴嘴和線材。支援 OrcaSlicer 內建的單線材預設。" };
                table.Controls.Add(hint, 0, 3);
                table.SetColumnSpan(hint, 2);
                var buttons = new FlowLayoutPanel { FlowDirection = FlowDirection.RightToLeft, Dock = DockStyle.Fill };
                var ok = new Button { Text = "儲存", DialogResult = DialogResult.OK, Enabled = false };
                var cancel = new Button { Text = "取消", DialogResult = DialogResult.Cancel };
                buttons.Controls.Add(ok);
                buttons.Controls.Add(cancel);
                table.Controls.Add(buttons, 0, 4);
                table.SetColumnSpan(buttons, 2);
                dialog.AcceptButton = ok;
                dialog.CancelButton = cancel;
                EventHandler touched = (sender, args) => ok.Enabled = machinePicker.SelectedIndex >= 0 &&
                    processPicker.SelectedIndex >= 0 && filamentPicker.SelectedIndex >= 0;
                processPicker.SelectedIndexChanged += touched;
                filamentPicker.SelectedIndexChanged += touched;
                machinePicker.SelectedIndexChanged += (sender, args) =>
                {
                    var machine = machinePicker.SelectedItem as Preset;
                    if (machine == null) return;
                    string vendor = Path.GetDirectoryName(Path.GetDirectoryName(machine.FilePath));
                    SetChoices(processPicker, Compatible(vendor, "process", machine), previous?.process?.Name);
                    SetChoices(filamentPicker, Compatible(vendor, "filament", machine), previous?.filament?.Name);
                    touched(sender, args);
                };
                machinePicker.Items.AddRange(machines);
                string current = CurrentMachine();
                machinePicker.SelectedItem = machines.FirstOrDefault(item =>
                    item.Name == (previous == null ? current : previous.machine.Name));
                return dialog.ShowDialog(owner) == DialogResult.OK
                    ? new SlicePresets((Preset)machinePicker.SelectedItem, (Preset)processPicker.SelectedItem,
                        (Preset)filamentPicker.SelectedItem)
                    : null;
            }
        }

        private static SlicePresets ChooseJsonProfiles(IWin32Window owner, SlicePresets previous)
        {
            string summary = previous == null ? "" :
                "\n\n已儲存：" + previous.machine.Name + "／" + previous.process.Name + "／" + previous.filament.Name;
            if (MessageBox.Show(owner, "此版 OrcaSlicer 的內建預設已封裝。\n按確定可依序選擇完整的印表機、流程與線材 JSON 預設。" +
                summary, "PrintSample 切片預設", MessageBoxButtons.OKCancel, MessageBoxIcon.Information) != DialogResult.OK)
                return null;
            var machine = PickJson(owner, "印表機／噴嘴", "machine");
            if (machine == null) return null;
            var process = PickJson(owner, "列印流程", "process");
            if (process == null) return null;
            var filament = PickJson(owner, "線材", "filament");
            if (filament == null) return null;
            if (!process.CompatibleWith(machine) || !filament.CompatibleWith(machine))
                throw new IOException("選取的流程或線材與印表機不相容。");
            return new SlicePresets(machine, process, filament);
        }

        private static Preset PickJson(IWin32Window owner, string label, string kind)
        {
            using (var picker = new OpenFileDialog { Title = "選擇 " + label + "預設", Filter = "JSON|*.json" })
            {
                if (picker.ShowDialog(owner) != DialogResult.OK) return null;
                var preset = new Preset(picker.FileName);
                if (Field(preset.Data, "type") != kind || String.IsNullOrWhiteSpace(preset.Name))
                    throw new IOException("請選用 " + label + " 的 OrcaSlicer JSON 預設。");
                return preset;
            }
        }

        private static Preset[] Compatible(string vendor, string kind, Preset machine)
        {
            return Available(vendor, kind).Where(item => item.CompatibleWith(machine))
                .OrderBy(item => item.Name, StringComparer.CurrentCultureIgnoreCase).ToArray();
        }

        private static void SetChoices(ComboBox picker, Preset[] options, string saved)
        {
            picker.Items.Clear();
            picker.Items.AddRange(options);
            picker.SelectedItem = options.FirstOrDefault(item => item.Name == saved);
        }

        private static ComboBox AddPicker(TableLayoutPanel table, string name, int row)
        {
            var title = new Label { Text = name, AutoSize = true, Anchor = AnchorStyles.Left };
            var picker = new ComboBox { AccessibleName = name, DropDownStyle = ComboBoxStyle.DropDownList,
                Dock = DockStyle.Top, IntegralHeight = false, DropDownHeight = 270 };
            table.Controls.Add(title, 0, row);
            table.Controls.Add(picker, 1, row);
            return picker;
        }
    }
}
