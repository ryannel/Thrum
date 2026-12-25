$ErrorActionPreference = "Stop"
# rust-toolchain.toml names the compiler. This command prints it, moves it or puts it on this computer.
if ($args[0] -eq "compiler") {
    $python = if ($env:THRUM_PYTHON) { $env:THRUM_PYTHON } else { "python3" }
    $rest = @($args | Select-Object -Skip 1)
    & $python (Join-Path $PSScriptRoot "scripts/rust_compiler.py") @rest
    exit $LASTEXITCODE
}
Push-Location $PSScriptRoot
$previousPath = $env:PATH
$previousIncremental = $env:CARGO_INCREMENTAL
$previousBuildIncremental = $env:CARGO_BUILD_INCREMENTAL
$previousForbidGpu = $env:THRUM_FORBID_GPU
$previousRequireGpu = $env:THRUM_REQUIRE_GPU
try {
    $channel = [regex]::Match((Get-Content rust-toolchain.toml -Raw), '(?m)^channel = "([^"]+)"').Groups[1].Value
    $compiler = & rustup which --toolchain $channel rustc
    if ($LASTEXITCODE -ne 0) { throw "Rust $channel is not installed: run ./dev.ps1 compiler install" }
    $env:PATH = "$(Split-Path $compiler)$([IO.Path]::PathSeparator)$previousPath"
    # A CPU command refuses a GPU, so a test that opens one without being listed fails.
    if ($args[0] -in "quick", "check", "check-all") {
        $env:THRUM_REQUIRE_GPU = $null
        $env:THRUM_FORBID_GPU = "1"
    } elseif ($args[0] -in "gpu-tests", "long-tests", "slow") {
        $env:THRUM_FORBID_GPU = $null
    }
    if ($args[0] -eq "cargo") {
        $env:CARGO_INCREMENTAL = $null
        $rest = @($args | Select-Object -Skip 1)
        # The features `./dev quick` builds with, for a command that names packages and not how to build. See `dev`.
        $words = if ($rest[0] -eq "nextest") { 2 } else { 1 }
        $own = @($rest | Select-Object -Skip $words)
        $end = [array]::IndexOf($own, "--")
        if ($end -ge 0) { $own = @($own | Select-Object -First $end) }
        $says = "^(-r|--release|--target(=.*)?|--manifest-path.*|--no-default-features|--all-features|--workspace|--all|--cargo-profile.*)$"
        if ($rest[0] -in "build", "b", "check", "c", "clippy", "test", "t", "nextest" -and
            ($own -cmatch "^(-p.*|--package(=.*)?)$") -and -not ($own -cmatch $says) -and
            -not ($words -eq 1 -and ($own -cmatch "^--profile(=.*)?$"))) {
            $after = @($rest | Select-Object -Skip $words)
            $rest = @($rest | Select-Object -First $words) + "-p", "dev-features", "--features", "dev-features/lines" + $after
        }
        # Cargo hands no --config to a command that is a program of its own.
        if ($rest[0] -eq "nextest") {
            $env:CARGO_BUILD_INCREMENTAL = "true"
            & rustup run $channel cargo @rest
        } else {
            & rustup run $channel cargo --config build.incremental=true @rest
        }
    } elseif ($args[0] -eq "play") {
        & rustup run $channel cargo run --locked --offline --quiet --package xtask -- @args
    } else {
        & rustup run $channel cargo run --locked --offline --quiet --package xtask --no-default-features -- @args
    }
    $result = $LASTEXITCODE
} finally {
    $env:PATH = $previousPath
    $env:CARGO_INCREMENTAL = $previousIncremental
    $env:CARGO_BUILD_INCREMENTAL = $previousBuildIncremental
    $env:THRUM_FORBID_GPU = $previousForbidGpu
    $env:THRUM_REQUIRE_GPU = $previousRequireGpu
    Pop-Location
}
exit $result
