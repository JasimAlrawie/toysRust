# Sets up the toolchain for PowerShell (the Git Bash version is env.sh). Use it with: . .\env.ps1
# Builds with the no-Visual-Studio toolchain: Rust gnullvm + LLVM-MinGW (see README).
$llvm = Get-ChildItem "$env:LOCALAPPDATA\Microsoft\WinGet\Packages" -Directory -Filter "MartinStorsjo.LLVM-MinGW.UCRT_*" -ErrorAction SilentlyContinue | Select-Object -First 1
$bin = if ($llvm) { Get-ChildItem $llvm.FullName -Recurse -Directory -Filter bin -ErrorAction SilentlyContinue | Where-Object { $_.FullName -match 'llvm-mingw-' } | Select-Object -First 1 }
if (-not $bin) {
    Write-Host "LLVM-MinGW no está instalado. Instálalo con: winget install MartinStorsjo.LLVM-MinGW.UCRT" -ForegroundColor Red
} else {
    $env:PATH = "$env:USERPROFILE\.cargo\bin;$($bin.FullName);$env:PATH"
}
if (-not $env:RUSTUP_TOOLCHAIN) { $env:RUSTUP_TOOLCHAIN = "stable-x86_64-pc-windows-gnullvm" }
$env:CARGO_BUILD_JOBS = "4"
Write-Host "Entorno listo. Compila con: cargo build --release" -ForegroundColor Green
