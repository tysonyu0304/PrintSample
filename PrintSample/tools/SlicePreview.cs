using System;
using System.Diagnostics;
using System.IO;
using System.IO.Compression;
using System.Linq;

namespace PrintSampleOrca
{
    internal static class SlicePreview
    {
        internal static string VerifySlice(string model)
        {
            string file = Path.Combine(Path.GetDirectoryName(model), "sliced.gcode.3mf");
            using (ZipArchive archive = ZipFile.OpenRead(file))
            {
                if (!archive.Entries.Any(entry => entry.Length > 0 &&
                    entry.FullName.EndsWith(".gcode", StringComparison.OrdinalIgnoreCase)))
                    throw new InvalidDataException("OrcaSlicer 輸出沒有切片路徑，請查看 slice.log。");
            }
            string result = Path.ChangeExtension(model, ".gcode.3mf");
            File.Move(file, result);
            return result;
        }

        internal static Process Open(string orca, string result, string profile)
        {
            string args = "\"" + result + "\"";
            if (!String.IsNullOrEmpty(profile))
                args += " --datadir \"" + profile + "\"";
            return Process.Start(new ProcessStartInfo(orca, args)
            {
                WorkingDirectory = Path.GetDirectoryName(orca),
                UseShellExecute = false
            }) ?? throw new IOException("切片已完成，無法開啟 OrcaSlicer 預覽。");
        }
    }
}
