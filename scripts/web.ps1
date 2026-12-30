# builds the web gallery into target/site: scripts/web.ps1 [-Serve]
# needs: rustup target add wasm32-unknown-unknown, and wasm-bindgen-cli at the
# version in Cargo.lock (cargo install wasm-bindgen-cli --version <it> --locked);
# wasm-opt (binaryen) on PATH shrinks the output further
param([switch]$Serve, [int]$Port = 8080)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$out = Join-Path $root 'target/site'

# panic messages name source files: keep this machine's paths out of the published module
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }
$rustupHome = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $HOME '.rustup' }
$env:RUSTFLAGS = "$env:RUSTFLAGS --remap-path-prefix=$(Join-Path $cargoHome 'registry/src')= --remap-path-prefix=$rustupHome= --remap-path-prefix=$root=".Trim()
$build = 'build', '-p', 'gpui-kit-winui-gallery', '--target', 'wasm32-unknown-unknown', '--profile', 'web'
if ($IsWindows -or $env:OS -eq 'Windows_NT') { & (Join-Path $PSScriptRoot 'cargo.ps1') @build } else { cargo @build }
if ($LASTEXITCODE) { exit $LASTEXITCODE }

Remove-Item -Recurse -Force $out -ErrorAction SilentlyContinue
$wasm = Join-Path $root 'target/wasm32-unknown-unknown/web/gpui-kit-winui-gallery.wasm'
wasm-bindgen $wasm --target web --no-typescript --out-dir (Join-Path $out 'wasm') --out-name gallery --remove-name-section --remove-producers-section
if ($LASTEXITCODE) { exit $LASTEXITCODE }
if (Get-Command wasm-opt -ErrorAction SilentlyContinue) {
    $bg = Join-Path $out 'wasm/gallery_bg.wasm'
    # the features rustc emits, named in case the target_features section is gone
    wasm-opt $bg -O2 --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext `
        --enable-mutable-globals --enable-reference-types --enable-multivalue -o $bg
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
}

$size = (Get-Item (Join-Path $out 'wasm/gallery_bg.wasm')).Length
# the README's list of ported controls, one line per section
$controls = foreach ($section in [regex]::Matches((Get-Content (Join-Path $root 'README.md') -Raw), '(?s)<b>([^<]+)</b> &nbsp;.*?</details>')) {
    $names = [regex]::Matches($section.Value, '(?m)^\| (.+?) \|[^|]*Done \|') | ForEach-Object { $_.Groups[1].Value }
    if ($names) { "          <li>$([Net.WebUtility]::HtmlEncode("$($section.Groups[1].Value): $($names -join ', ')"))</li>" }
}
$html = (Get-Content (Join-Path $root 'crates/gallery/web/index.html') -Raw).Replace('{{WASM_BYTES}}', "$size").Replace('{{CONTROLS}}', $controls -join "`n")
[IO.File]::WriteAllText((Join-Path $out 'index.html'), $html)
Copy-Item (Join-Path $root 'docs/logo.svg'), (Join-Path $root 'docs/screenshot.png'), (Join-Path $root 'crates/gallery/web/sw.js') $out
Write-Host ("target/site: {0:N1} MB wasm" -f ($size / 1MB))

if ($Serve) {
    Write-Host "serving http://localhost:$Port"
    py -m http.server $Port --directory $out
}
