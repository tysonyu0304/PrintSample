param([Parameter(Mandatory=$true)][string]$Package)

$ErrorActionPreference = 'Stop'
$work = Join-Path ([IO.Path]::GetTempPath()) ('printsample-handoff-' + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $work | Out-Null
$release = Join-Path $work 'release.txt'
try {
    $stub = [IO.Path]::Combine($work, 'orca-slicer.exe')
    $source = Join-Path $work 'Receiver.cs'
    @'
using System;
using System.IO;
using System.Threading;

static class Receiver
{
    static int Main(string[] args)
    {
        string folder = AppDomain.CurrentDomain.BaseDirectory;
        File.WriteAllText(Path.Combine(folder, "opened.txt"), args[0]);
        for (int i = 0; i < 120; i++)
        {
            if (File.Exists(Path.Combine(folder, "release.txt"))) break;
            Thread.Sleep(100);
        }
        File.WriteAllText(Path.Combine(folder, "closed.txt"), "closed");
        return 0;
    }
}
'@ | Set-Content -LiteralPath $source -Encoding ascii
    $csc = Join-Path $env:SystemRoot 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
    & $csc /nologo /target:exe "/out:$stub" $source
    if ($LASTEXITCODE -ne 0) { throw 'Could not compile the slicer test process.' }

    $dll = (Resolve-Path -LiteralPath (Join-Path $Package 'PrintSampleOrca.dll')).Path
    $type = [Reflection.Assembly]::LoadFrom($dll).GetType('PrintSampleOrca.OrcaAddIn')
    $launch = $type.GetMethod('StartOrcaLauncher', [Reflection.BindingFlags]'Static, NonPublic')
    $model = [IO.Path]::Combine($work, ('Part ' + [char]0x6e2c + [char]0x8a66 + '.3mf'))
    [IO.File]::WriteAllBytes($model, [byte[]](80, 75, 3, 4))

    $helper = $launch.Invoke($null, @($stub, $model))
    try {
        if (-not $helper.WaitForExit(4000) -or $helper.ExitCode -ne 0) {
            throw 'The handoff helper did not finish while the slicer was open.'
        }
    } finally { $helper.Dispose() }
    $opened = Join-Path $work 'opened.txt'
    for ($i = 0; $i -lt 40 -and -not (Test-Path -LiteralPath $opened); $i++) { Start-Sleep -Milliseconds 100 }
    if ([IO.File]::ReadAllText($opened) -cne $model) { throw 'The slicer received a different model path.' }
    if (Test-Path -LiteralPath (Join-Path $work 'closed.txt')) {
        throw 'The launcher did not return until the slicer closed.'
    }

    $invalid = [IO.Path]::Combine($work, 'invalid.3mf')
    [IO.File]::WriteAllText($invalid, 'not a 3mf')
    $helper = $launch.Invoke($null, @($stub, $invalid))
    try {
        if (-not $helper.WaitForExit(4000) -or $helper.ExitCode -eq 0) {
            throw 'The launcher did not reject invalid geometry.'
        }
    } finally { $helper.Dispose() }
    if (-not (Test-Path -LiteralPath (Join-Path $work 'launch-error.txt'))) {
        throw 'The launcher did not record the failure for the add-in.'
    }
    Write-Host 'Passed: the helper returned while the slicer was open, preserved the path, and reported invalid input.'
} finally {
    [IO.File]::WriteAllText($release, '')
}
