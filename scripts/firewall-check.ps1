# The Server Picker's rules in a real Windows firewall: written, replaced and
# taken away by the program itself. For the build online, whose user is an
# administrator that Windows does not ask. The addresses are ones kept for
# documentation, and the rules are for a program that is not there.
#
#   scripts/firewall-check.ps1 target/release/dcmm.exe

param([Parameter(Mandatory)][string]$Exe)
$ErrorActionPreference = 'Stop'

$key = 'HKLM:\SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\FirewallRules'
$program = 'C:\Program Files (x86)\Steam\steamapps\common\Deadlock\game\bin\win64\deadlock.exe'
$file = Join-Path ([IO.Path]::GetTempPath()) 'dcmm plan (check).json'

function Get-OurRules {
    @((Get-ItemProperty $key).PSObject.Properties | Where-Object { $_.Value -is [string] -and $_.Value -like '*|Name=DCMM Server Picker - *' } | ForEach-Object { $_.Value })
}

function Start-Dcmm([string[]]$Arguments) {
    (Start-Process -FilePath $Exe -ArgumentList $Arguments -Wait -PassThru).ExitCode
}

function Invoke-Plan([hashtable]$Block, [string[]]$Delete, [string]$Fingerprint) {
    $plan = [ordered]@{ program = $program; block = $Block; delete = @($Delete); deleteBlockers = @() } | ConvertTo-Json -Compress -Depth 5
    [IO.File]::WriteAllText($file, $plan)
    if (-not $Fingerprint) { $Fingerprint = (Get-FileHash $file -Algorithm SHA256).Hash.ToLower() }
    Start-Dcmm @('--firewall-plan', "`"$file`"", $Fingerprint)
}

function Assert([bool]$Right, [string]$What) {
    if (-not $Right) {
        Get-OurRules | ForEach-Object { Write-Host "  rule: $_" }
        throw "firewall check: $What"
    }
    Write-Host "ok  $What"
}

$two = @{ zza = @('203.0.113.1', '203.0.113.2'); zzb = @('198.51.100.7') }
try {
    Assert ((Invoke-Plan $two @()) -eq 0) 'two places are blocked'
    $rules = Get-OurRules
    $rules | ForEach-Object { Write-Host "    $_" }
    Assert ($rules.Count -eq 2) 'there is a rule for each'
    Assert (@($rules | Where-Object { $_ -like "*|App=$program|*" -and $_ -like '*|Dir=Out|*' -and $_ -like '*Action=Block|*' -and $_ -like '*|Active=TRUE|*' }).Count -eq 2) 'they block what Deadlock sends, and nothing else'
    Assert (@($rules | Where-Object { $_ -like '*203.0.113.1*' -and $_ -like '*203.0.113.2*' }).Count -eq 1) 'all relays of a place are in its rule'
    Assert ((Invoke-Plan $two @() ('0' * 64)) -eq 2) 'a plan that was changed on its way is refused'
    Assert ((Invoke-Plan @{ zza = @('203.0.113.9') } @('zza')) -eq 0) 'a rule is written anew'
    Assert (@(Get-OurRules | Where-Object { $_ -like '*203.0.113.9*' }).Count -eq 1 -and (Get-OurRules).Count -eq 2) 'the new one took the place of the old one'
    Assert ((Start-Dcmm @('--firewall-open-all')) -eq 0) 'the uninstaller''s call goes through'
    Assert ((Get-OurRules).Count -eq 0) 'no rule is left'
    Assert ((Start-Dcmm @('--firewall-open-all')) -eq 0) 'without a rule there is nothing to do'
}
finally {
    Remove-Item $file -ErrorAction SilentlyContinue
    foreach ($code in 'zza', 'zzb') { netsh advfirewall firewall delete rule "name=DCMM Server Picker - $code" | Out-Null }
}
exit 0
