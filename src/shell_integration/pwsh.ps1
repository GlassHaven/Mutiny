# Mutiny bundled PowerShell integration (pwsh / Windows PowerShell).
# Loads the user's own $PROFILE first when present, then wraps `prompt` to emit
# OSC 133;D (last exit status), OSC 7 (working directory), and OSC 133;A / B
# prompt boundaries without modifying any file in the user's home directory.

if ($PROFILE -and (Test-Path -LiteralPath $PROFILE)) {
    try { . $PROFILE } catch {}
}

$global:__mutiny_first_prompt = $true
$global:__mutiny_orig_prompt = $function:prompt

function global:prompt {
    $origQuestion = $?
    $exitCode = if (-not $origQuestion) {
        if ($null -ne $LASTEXITCODE -and $LASTEXITCODE -ne 0) { [int]$LASTEXITCODE } else { 1 }
    } else {
        0
    }
    $esc = [char]27
    $bel = [char]7
    $out = ""
    if (-not $global:__mutiny_first_prompt) {
        $out += "${esc}]133;D;${exitCode}${bel}"
    }
    $global:__mutiny_first_prompt = $false

    try {
        $hostName = if ($env:COMPUTERNAME) { $env:COMPUTERNAME } else { [System.Net.Dns]::GetHostName() }
        $pwdPath = ($executionContext.SessionState.Path.CurrentLocation.ProviderPath -replace '\\', '/')
        if ($pwdPath -notmatch '^/') { $pwdPath = "/$pwdPath" }
        $encoded = [System.Uri]::EscapeUriString($pwdPath)
        $out += "${esc}]7;file://${hostName}${encoded}${bel}"
    } catch {}

    $inner = if ($global:__mutiny_orig_prompt) { & $global:__mutiny_orig_prompt } else { "PS $($executionContext.SessionState.Path.CurrentLocation)> " }
    return "${out}${esc}]133;A${bel}${inner}${esc}]133;B${bel}"
}

if (Get-Module -Name PSReadLine -ErrorAction SilentlyContinue) {
    try {
        Set-PSReadLineKeyHandler -Key Enter -ScriptBlock {
            [Microsoft.PowerShell.PSConsoleReadLine]::AcceptLine()
            [Console]::Write("$([char]27)]133;C$([char]7)")
        }
    } catch {}
}
