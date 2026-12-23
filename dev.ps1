$ErrorActionPreference = "Stop"
Push-Location $PSScriptRoot
$previousPath = $env:PATH
$previousIncremental = $env:CARGO_INCREMENTAL
$previousForbidGpu = $env:THRUM_FORBID_GPU
$previousRequireGpu = $env:THRUM_REQUIRE_GPU
try {
    $compiler = & rustup which --toolchain stable rustc
    if ($LASTEXITCODE -ne 0) { throw "Install stable Rust first; see README.md" }
    $env:PATH = "$(Split-Path $compiler)$([IO.Path]::PathSeparator)$previousPath"
    # The checks that judge a commit do not reuse rustc's incremental query cache. The rest build with it.
    if ($args[0] -in "check", "check-all", "gpu-tests", "long-tests", "slow") {
        $env:CARGO_INCREMENTAL = "0"
    } elseif ($args[0] -in "cargo", "quick") {
        $env:CARGO_INCREMENTAL = $null
    }
    # A CPU command refuses a GPU, so a test that opens one without being listed fails.
    if ($args[0] -in "quick", "check", "check-all") {
        $env:THRUM_REQUIRE_GPU = $null
        $env:THRUM_FORBID_GPU = "1"
    } elseif ($args[0] -in "gpu-tests", "long-tests", "slow") {
        $env:THRUM_FORBID_GPU = $null
    }
    if ($args[0] -eq "cargo") {
        $rest = @($args | Select-Object -Skip 1)
        & rustup run stable cargo --config build.incremental=true @rest
    } elseif ($args[0] -eq "play") {
        & rustup run stable cargo run --locked --offline --quiet --package xtask -- @args
    } else {
        & rustup run stable cargo run --locked --offline --quiet --package xtask --no-default-features -- @args
    }
    $result = $LASTEXITCODE
} finally {
    $env:PATH = $previousPath
    $env:CARGO_INCREMENTAL = $previousIncremental
    $env:THRUM_FORBID_GPU = $previousForbidGpu
    $env:THRUM_REQUIRE_GPU = $previousRequireGpu
    Pop-Location
}
exit $result
