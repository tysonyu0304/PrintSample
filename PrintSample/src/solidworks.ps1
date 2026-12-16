param(
    [Parameter(Mandatory=$true)][string]$Source,
    [string]$Preview,
    [string]$Step,
    [string]$ThreeMf
)

$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false)

try {
    $class = (Get-Item 'Registry::HKEY_CLASSES_ROOT\SldWorks.Application\CLSID').GetValue('')
    $server = (Get-Item "Registry::HKEY_CLASSES_ROOT\CLSID\$class\LocalServer32").GetValue('')
    $installation = Split-Path -Parent ([regex]::Match($server, '^"?(.+?\.exe)', 'IgnoreCase').Groups[1].Value)
    $api = Join-Path $installation 'api\redist'
    $interop = Join-Path $api 'SolidWorks.Interop.sldworks.dll'
    $constants = Join-Path $api 'SolidWorks.Interop.swconst.dll'
    [void][Reflection.Assembly]::LoadFrom($interop)
    [void][Reflection.Assembly]::LoadFrom($constants)
    Add-Type -ReferencedAssemblies @($interop, $constants, 'System.dll') -TypeDefinition @'
using System;
using System.IO;
using System.Runtime.InteropServices;
using SolidWorks.Interop.sldworks;
using SolidWorks.Interop.swconst;

public static class PrintSampleCad {
    private const string ProgId = "SldWorks.Application";
    private const int MaxPreviewValues = 9000000;

    private static void Report(string key, string message) {
        Console.WriteLine(key + "\t" + message.Replace('\r', ' ').Replace('\n', ' '));
    }

    private static bool SameFile(IModelDoc2 doc, string path) {
        if (doc == null || String.IsNullOrEmpty(path)) return false;
        string current = doc.GetPathName();
        return !String.IsNullOrEmpty(current) &&
            String.Equals(Path.GetFullPath(current), Path.GetFullPath(path), StringComparison.OrdinalIgnoreCase);
    }

    public static void Run(string source, string preview, string step, string threeMf) {
        ISldWorks app;
        try {
            app = (ISldWorks)Marshal.GetActiveObject(ProgId);
        } catch (COMException error) {
            if (error.ErrorCode != unchecked((int)0x800401E3)) throw;
            app = (ISldWorks)Activator.CreateInstance(Type.GetTypeFromProgID(ProgId, true));
            app.Visible = true;
        }

        IModelDoc2 prior = app.ActiveDoc as IModelDoc2;
        IModelDoc2 doc = app.GetOpenDocumentByName(source) as IModelDoc2;
        bool opened = false;
        try {
            if (!SameFile(doc, source)) {
                string workingDirectory = app.GetCurrentWorkingDirectory();
                int errors = 0, warnings = 0;
                try {
                    app.SetCurrentWorkingDirectory(Path.GetDirectoryName(source));
                    doc = app.OpenDoc6(source, (int)swDocumentTypes_e.swDocPART,
                        (int)(swOpenDocOptions_e.swOpenDocOptions_Silent | swOpenDocOptions_e.swOpenDocOptions_ReadOnly),
                        "", ref errors, ref warnings) as IModelDoc2;
                    opened = SameFile(doc, source) && (warnings & (int)swFileLoadWarning_e.swFileLoadWarning_AlreadyOpen) == 0;
                } finally {
                    if (!String.IsNullOrEmpty(workingDirectory)) app.SetCurrentWorkingDirectory(workingDirectory);
                }
                if (!SameFile(doc, source) || errors != 0)
                    throw new InvalidOperationException("OpenDoc6 could not open the requested part. Code 0x" + errors.ToString("X"));
                warnings &= ~((int)swFileLoadWarning_e.swFileLoadWarning_ReadOnly | (int)swFileLoadWarning_e.swFileLoadWarning_AlreadyOpen);
                if (warnings != 0) Report("warning", "SOLIDWORKS open warning 0x" + warnings.ToString("X"));
            } else if (doc.GetSaveFlag()) {
                throw new InvalidOperationException("Save changes in SOLIDWORKS before previewing or exporting this part.");
            }

            string config = doc.ConfigurationManager.ActiveConfiguration.Name;
            Report("configuration", config);
            if (!String.IsNullOrEmpty(preview)) {
                try {
                    WritePreview((IPartDoc)doc, preview);
                    Report("preview", "");
                } catch (Exception error) {
                    Report("preview_error", error.Message);
                }
            }
            if (String.IsNullOrEmpty(step) && String.IsNullOrEmpty(threeMf)) return;

            if (!SameFile(app.ActiveDoc as IModelDoc2, source)) {
                int activation = 0;
                app.ActivateDoc3(doc.GetTitle(), false, (int)swRebuildOnActivation_e.swDontRebuildActiveDoc, ref activation);
                if (!SameFile(app.ActiveDoc as IModelDoc2, source))
                    throw new InvalidOperationException("Could not activate the requested part. Code 0x" + activation.ToString("X"));
                if (activation != 0) Report("warning", "SOLIDWORKS activation warning 0x" + activation.ToString("X"));
            }
            ISelectionMgr selection = doc.SelectionManager as ISelectionMgr;
            selection.SuspendSelectionList();
            try {
                Save(app, doc, "step", step);
                Save(app, doc, "3mf", threeMf);
            } finally {
                selection.ResumeSelectionList2(false);
            }
        } finally {
            if (opened) app.CloseDoc(doc.GetTitle());
            if (prior != null && !(app.ActiveDoc is IModelDoc2 && Object.ReferenceEquals(app.ActiveDoc, prior))) {
                int activation = 0;
                app.ActivateDoc3(prior.GetTitle(), false, (int)swRebuildOnActivation_e.swDontRebuildActiveDoc, ref activation);
            }
        }
    }

    private static void WritePreview(IPartDoc part, string path) {
        int count = part.GetTessTriangleCount();
        if (count > MaxPreviewValues / 9) throw new InvalidDataException("This part is too large for the preview.");
        float[] values = part.GetTessTriangles(true) as float[];
        if (values == null || values.Length == 0 || values.Length % 9 != 0 || values.Length > MaxPreviewValues)
            throw new InvalidDataException("No supported display mesh is available for this configuration.");
        using (BinaryWriter writer = new BinaryWriter(File.Create(path))) {
            foreach (float coordinate in values) writer.Write(coordinate * 1000f);
        }
    }

    private static void Save(ISldWorks app, IModelDoc2 doc, string kind, string path) {
        if (String.IsNullOrEmpty(path)) return;
        try {
            if (kind == "3mf") SaveThreeMf(app, doc, path);
            else SaveNative(doc, kind, path);
            Report(kind, "");
        } catch (Exception error) {
            Report(kind + "_error", error.Message);
        }
    }

    private static void SaveThreeMf(ISldWorks app, IModelDoc2 doc, string path) {
        int unit = (int)swUserPreferenceIntegerValue_e.swExportStlUnits;
        int preview = (int)swUserPreferenceToggle_e.swSTLPreview;
        int info = (int)swUserPreferenceToggle_e.sw3MFShowInfoOnSave;
        int oldUnit = app.GetUserPreferenceIntegerValue(unit);
        bool oldPreview = app.GetUserPreferenceToggle(preview);
        bool oldInfo = app.GetUserPreferenceToggle(info);
        try {
            app.SetUserPreferenceIntegerValue(unit, (int)swLengthUnit_e.swMM);
            app.SetUserPreferenceToggle(preview, false);
            app.SetUserPreferenceToggle(info, false);
            if (app.GetUserPreferenceIntegerValue(unit) != (int)swLengthUnit_e.swMM ||
                app.GetUserPreferenceToggle(preview) || app.GetUserPreferenceToggle(info))
                throw new InvalidOperationException("SOLIDWORKS did not accept the 3MF export options.");
            SaveNative(doc, "3mf", path);
        } finally {
            app.SetUserPreferenceIntegerValue(unit, oldUnit);
            app.SetUserPreferenceToggle(preview, oldPreview);
            app.SetUserPreferenceToggle(info, oldInfo);
            if (app.GetUserPreferenceIntegerValue(unit) != oldUnit ||
                app.GetUserPreferenceToggle(preview) != oldPreview ||
                app.GetUserPreferenceToggle(info) != oldInfo)
                Report("warning", "SOLIDWORKS could not restore all previous 3MF options.");
        }
    }

    private static void SaveNative(IModelDoc2 doc, string kind, string path) {
        int errors = 0, warnings = 0;
        bool ok = doc.Extension.SaveAs3(path, (int)swSaveAsVersion_e.swSaveAsCurrentVersion,
            (int)(swSaveAsOptions_e.swSaveAsOptions_Silent | swSaveAsOptions_e.swSaveAsOptions_Copy),
            null, null, ref errors, ref warnings);
        if (!ok || errors != 0 || !File.Exists(path))
            throw new IOException(kind + " export failed. SOLIDWORKS code 0x" + errors.ToString("X"));
        if (warnings != 0) Report("warning", kind + " export warning 0x" + warnings.ToString("X"));
    }
}
'@
    [PrintSampleCad]::Run($Source, $Preview, $Step, $ThreeMf)
} catch {
    [Console]::WriteLine("error`t" + $_.Exception.GetBaseException().Message.Replace("`r", ' ').Replace("`n", ' '))
    exit 1
}
