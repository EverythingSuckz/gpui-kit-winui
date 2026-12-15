$ErrorActionPreference = 'Stop'

if (-not $env:VCINSTALLDIR) {
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    if (-not (Test-Path $vswhere)) { throw 'vswhere.exe not found. Install the Visual Studio Build Tools with the C++ workload.' }
    $vcvars = $null
    foreach ($root in (& $vswhere -all -prerelease -products * -property installationPath)) {
        $tools = Join-Path $root 'VC\Tools\MSVC'
        $candidate = Join-Path $root 'VC\Auxiliary\Build\vcvars64.bat'
        if (-not (Test-Path $tools) -or -not (Test-Path $candidate)) { continue }
        $complete = Get-ChildItem $tools -Directory |
            Where-Object { Test-Path (Join-Path $_.FullName 'lib\x64\msvcrt.lib') }
        if ($complete) { $vcvars = $candidate; break }
    }
    if (-not $vcvars) { throw 'No Visual Studio install with a complete x64 C++ toolset was found.' }
    cmd /c "`"$vcvars`" >nul 2>&1 && set" | ForEach-Object {
        if ($_ -match '^([^=]+)=(.*)$') { Set-Item -Path "Env:$($Matches[1])" -Value $Matches[2] }
    }
}

& cargo @args
exit $LASTEXITCODE
