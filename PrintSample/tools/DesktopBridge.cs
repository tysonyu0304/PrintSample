using System;
using System.IO;
using System.Windows.Forms;

namespace PrintSampleOrca
{
    internal static class DesktopBridge
    {
        [STAThread]
        private static int Main(string[] args)
        {
            if (args.Length != 3 && (args.Length != 4 || args[0] != "--prepare")) return 1;
            string orca = args[1];
            string target = args[2];
            string folder = args[0] == "--preview" ? Path.GetDirectoryName(target) : target;
            try
            {
                if (args[0] == "--preview")
                {
                    var result = SlicePreview.VerifySlice(target);
                    var profile = SlicePresets.PreviewDataDirectory(folder, false);
                    using (SlicePreview.Open(orca, result, profile)) { }
                    return 0;
                }
                if (args[0] != "--prepare" && args[0] != "--choose") return 1;
                var settings = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
                    "PrintSampleOrca", "SlicePresets.txt");
                var presets = SlicePresets.Load(settings, orca);
                if (args[0] == "--choose" || presets == null)
                {
                    Application.EnableVisualStyles();
                    presets = SlicePresets.Choose(null, orca, presets);
                    if (presets == null) return 2;
                    presets.Save(settings);
                }
                if (args[0] == "--prepare") presets.WriteJob(folder, args.Length == 4 ? args[3] : null);
                return 0;
            }
            catch (Exception error)
            {
                File.WriteAllText(Path.Combine(folder, "desktop-error.txt"), error.Message);
                return 1;
            }
        }
    }
}
