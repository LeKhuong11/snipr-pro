# Compresses the text recognition files for the release, in a format that Windows itself
# can unpack, and prints the table for src/ocr/files.rs.
param([Parameter(Mandatory)][string]$From, [Parameter(Mandatory)][string]$Out)
$ErrorActionPreference = 'Stop'
# Shows the reason on the page of the run, which needs no login, unlike the log.
trap {
    "::error::$("$_ (line $($_.InvocationInfo.ScriptLineNumber))" -replace "`r?`n", '%0A')"
    exit 1
}
Add-Type @'
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;
public static class Lzms {
    const uint Algorithm = 5;
    [DllImport("cabinet.dll", SetLastError = true)]
    static extern bool CreateCompressor(uint algorithm, IntPtr allocation, out IntPtr handle);
    [DllImport("cabinet.dll", SetLastError = true)]
    static extern bool Compress(IntPtr handle, byte[] data, UIntPtr size, byte[] packed, UIntPtr room, out UIntPtr packedSize);
    [DllImport("cabinet.dll")]
    static extern bool CloseCompressor(IntPtr handle);

    public static byte[] Pack(byte[] data) {
        IntPtr handle;
        if (!CreateCompressor(Algorithm, IntPtr.Zero, out handle)) throw new Win32Exception();
        try {
            UIntPtr size;
            // Fails by design: it only tells how much room is needed at most.
            Compress(handle, data, (UIntPtr)data.Length, null, UIntPtr.Zero, out size);
            var packed = new byte[(int)size];
            if (!Compress(handle, data, (UIntPtr)data.Length, packed, size, out size)) throw new Win32Exception();
            Array.Resize(ref packed, (int)size);
            return packed;
        } finally { CloseCompressor(handle); }
    }
}
'@
function Get-Sha256([string]$path) { (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLower() }

New-Item $Out -ItemType Directory -Force | Out-Null
$Out = (Resolve-Path $Out).Path
$rows = foreach ($name in 'tesseract.exe', 'eng.traineddata', 'vie.traineddata', 'jpn.traineddata') {
    $file = Get-Item -LiteralPath "$From\$name"
    $packed = "$Out\$name.lzms"
    [IO.File]::WriteAllBytes($packed, [Lzms]::Pack([IO.File]::ReadAllBytes($file.FullName)))
    "File { name: `"$name`", packed_size: $((Get-Item $packed).Length), size: $($file.Length), " +
        "packed_hash: `"$(Get-Sha256 $packed)`", hash: `"$(Get-Sha256 $file.FullName)`" },"
}
Copy-Item "$PSScriptRoot\LICENSES.txt" $Out
"::notice title=files::$($rows -join '%0A')"
