<#
    Test de bout en bout, en conditions réelles (droits administrateur requis) :
      1. photographie de l'état du système ;
      2. désactivation complète (profil Strict + redirection) ;
      3. vérification de chaque module et du blocage effectif de msedge.exe par Windows ;
      4. ré-application (idempotence) ;
      5. restauration complète ;
      6. comparaison avec la photographie initiale : tout doit être identique,
         à l'exception des résidus de la v2, qui sont volontairement nettoyés.
#>
param([string]$Report = (Join-Path $env:TEMP 'EdgeManager-E2E.log'))

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$engine = Join-Path $root 'edge.ps1'
$exe = Join-Path $root 'dist\EdgeManager.exe'
$Script:Fail = 0
$Script:Pass = 0
Set-Content -Path $Report -Value "Edge Manager - test de bout en bout - $(Get-Date)" -Encoding UTF8

function Out-Line([string]$Text) { Add-Content -Path $Report -Value $Text -Encoding UTF8; Write-Host $Text }
function Check([bool]$Ok, [string]$Name) {
    if ($Ok) { $Script:Pass++; Out-Line "  [PASS] $Name" } else { $Script:Fail++; Out-Line "  [FAIL] $Name" }
}
function Invoke-Engine([string[]]$Arguments) {
    $out = & powershell.exe -NoProfile -ExecutionPolicy Bypass -File $engine @Arguments 2>&1 | Out-String
    return [pscustomobject]@{ Code = $LASTEXITCODE; Output = $out }
}
function Get-Status { (Invoke-Engine @('-Action', 'Status', '-Json')).Output | ConvertFrom-Json }

function Get-KeyDump([string]$Path) {
    $base = [Microsoft.Win32.RegistryKey]::OpenBaseKey('LocalMachine', 'Registry64')
    try {
        $k = $base.OpenSubKey($Path)
        if (-not $k) { return '<absente>' }
        $items = foreach ($n in ($k.GetValueNames() | Sort-Object)) {
            $v = $k.GetValue($n, $null, 'DoNotExpandEnvironmentNames')
            "$n=$($k.GetValueKind($n)):$(@($v) -join ',')"
        }
        $subs = ($k.GetSubKeyNames() | Sort-Object) -join ','
        $k.Close()
        return "[$subs] " + ($items -join ' | ')
    } finally { $base.Close() }
}

function Get-Snapshot {
    $s = [ordered]@{}
    foreach ($p in @('SOFTWARE\Policies\Microsoft\Edge', 'SOFTWARE\Policies\Microsoft\EdgeUpdate',
                     'SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\msedge.exe',
                     'SOFTWARE\WOW6432Node\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\msedge.exe',
                     'SOFTWARE\EdgeManager')) { $s["REG $p"] = Get-KeyDump $p }
    foreach ($svc in @('edgeupdate', 'edgeupdatem', 'MicrosoftEdgeElevationService')) {
        $base = [Microsoft.Win32.RegistryKey]::OpenBaseKey('LocalMachine', 'Registry64')
        $k = $base.OpenSubKey("SYSTEM\CurrentControlSet\Services\$svc")
        $s["SVC $svc"] = if ($k) { "Start=$($k.GetValue('Start')) DelayedAutostart=$($k.GetValue('DelayedAutostart'))"; $k.Close() } else { '<absent>' }
        $base.Close()
    }
    $s['HOSTS sha256'] = (Get-FileHash "$env:SystemRoot\System32\drivers\etc\hosts" -Algorithm SHA256).Hash
    $s['HOSTS readonly'] = (Get-Item "$env:SystemRoot\System32\drivers\etc\hosts" -Force).IsReadOnly
    $s['PROGRAMFILES Edge Manager'] = Test-Path (Join-Path $env:ProgramW6432 'Edge Manager')
    $lnk = @("$env:PUBLIC\Desktop", "$env:ProgramData\Microsoft\Windows\Start Menu\Programs", [Environment]::GetFolderPath('Desktop')) |
           ForEach-Object { Get-ChildItem -LiteralPath $_ -Filter 'Microsoft Edge*.lnk' -ErrorAction SilentlyContinue } | ForEach-Object FullName
    $s['SHORTCUTS'] = ($lnk | Sort-Object) -join ' ; '
    $svcCom = New-Object -ComObject Schedule.Service; $svcCom.Connect()
    $s['TASKS'] = (@($svcCom.GetFolder('\').GetTasks(1)) | Where-Object { $_.Name -like '*Edge*Update*' } | ForEach-Object { "$($_.Name)=$($_.Enabled)" }) -join ' ; '
    return $s
}

Out-Line ''
Out-Line '== 1. État initial'
if (-not ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    Out-Line '  [FAIL] Ce test doit être exécuté en administrateur.'; exit 1
}
$before = Get-Snapshot
$s0 = Get-Status
Out-Line "  Verdict initial : $($s0.Overall) - résidus v2 : $(@($s0.Legacy).Count)"
foreach ($k in $before.Keys) { Out-Line ("    {0,-34} {1}" -f $k, $before[$k]) }

Out-Line ''
Out-Line '== 2. Désactivation (profil Strict, redirection, moteur Google)'
$sw = [Diagnostics.Stopwatch]::StartNew()
$r = Invoke-Engine @('-Action', 'Disable', '-Preset', 'Strict', '-RedirectorSource', $exe, '-SearchEngine', 'google', '-Silent')
Out-Line "  Durée : $([math]::Round($sw.Elapsed.TotalSeconds, 1)) s"
Check ($r.Code -eq 0) "Code de sortie 0 (obtenu : $($r.Code))"

Out-Line ''
Out-Line '== 3. Vérifications'
$s1 = Get-Status
Check ($s1.Overall -eq 'Protected') "Verdict : Protected (obtenu : $($s1.Overall))"
foreach ($m in $s1.Modules) { Check ($m.State -in @('Applied', 'NotApplicable')) "Module $($m.Id) : $($m.State) - $($m.Detail)" }
Check ($s1.BlockMode -eq 'Redirect') "Mode de blocage : redirection ($($s1.BlockMode))"
Check (@($s1.Legacy).Count -eq 0) "Résidus v2 nettoyés ($(@($s1.Legacy).Count) restant)"
Check (Test-Path (Join-Path $env:ProgramW6432 'Edge Manager\EdgeManager.exe')) 'Redirecteur installé dans Program Files'
Check ((Get-ItemProperty 'HKLM:\SOFTWARE\EdgeManager').SearchEngine -eq 'google') 'Moteur de recherche enregistré pour le redirecteur'
Check ((Get-Acl "$env:ProgramData\EdgeManager").AreAccessRulesProtected) 'Dossier de données réservé aux administrateurs'
$logAcl = (Get-Acl "$env:ProgramData\EdgeManager\Logs\EdgeManager.log").Access | Where-Object { $_.IdentityReference.Translate([Security.Principal.SecurityIdentifier]).Value -eq 'S-1-5-32-545' }
Check ([bool]$logAcl -and -not ($logAcl.FileSystemRights -match 'Write|Modify|FullControl')) 'Journal lisible (et non modifiable) par les utilisateurs standard'
Check ((Get-Content "$env:SystemRoot\System32\drivers\etc\hosts" -Raw) -match 'EdgeManager BEGIN') 'Bloc hosts présent'
$wv = (Get-ItemProperty 'HKLM:\SOFTWARE\Policies\Microsoft\EdgeUpdate' -ErrorAction SilentlyContinue)
Check ($null -eq $wv.UpdateDefault -and $null -eq $wv.'Update{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}') 'Aucune stratégie ne bloque WebView2'

# Blocage effectif par Windows : msedge.exe (EdgeCore ou Edge) doit lancer le redirecteur à la place
$msedge = @(Get-ChildItem "${env:ProgramFiles(x86)}\Microsoft\Edge*\Application\msedge.exe", "${env:ProgramFiles(x86)}\Microsoft\EdgeCore\*\msedge.exe" -ErrorAction SilentlyContinue | Select-Object -First 1)
if ($msedge.Count -gt 0) {
    $trace = Join-Path $env:TEMP ('em-trace-' + [guid]::NewGuid().ToString('N') + '.log')
    $env:EDGEMANAGER_TRACE = $trace
    $p = Start-Process -FilePath $msedge[0].FullName -ArgumentList '--no-startup-window' -PassThru
    $p.WaitForExit(15000) | Out-Null
    Start-Sleep -Milliseconds 500
    Remove-Item Env:\EDGEMANAGER_TRACE
    $traced = if (Test-Path $trace) { Get-Content $trace -Raw -Encoding UTF8 } else { '' }
    Check ($traced -match '^\S+\tSilent\t') "Windows lance le redirecteur à la place de msedge.exe (trace : $($traced.Trim() -replace '\s+', ' '))"
    Check ($p.HasExited -and $p.ExitCode -eq 0) 'Lancement en arrière-plan ignoré silencieusement (code 0)'
    Remove-Item $trace -ErrorAction SilentlyContinue
    Start-Sleep -Seconds 1
    Check (@(Get-Process msedge -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $msedge[0].FullName }).Count -eq 0) 'Aucun processus msedge.exe démarré'
} else { Out-Line '  [INFO] Aucun msedge.exe présent : test de lancement réel ignoré' }

Out-Line ''
Out-Line '== 4. Ré-application (idempotence)'
$r2 = Invoke-Engine @('-Action', 'Disable', '-Preset', 'Strict', '-RedirectorSource', $exe, '-SearchEngine', 'google', '-Silent')
Check ($r2.Code -eq 0) "Code de sortie 0 (obtenu : $($r2.Code))"
$hostsBlocks = ([regex]::Matches((Get-Content "$env:SystemRoot\System32\drivers\etc\hosts" -Raw), 'EdgeManager BEGIN')).Count
Check ($hostsBlocks -eq 1) "Un seul bloc hosts ($hostsBlocks)"

Out-Line ''
Out-Line '== 5. Restauration complète'
$sw.Restart()
$r3 = Invoke-Engine @('-Action', 'Enable', '-Silent')
Out-Line "  Durée : $([math]::Round($sw.Elapsed.TotalSeconds, 1)) s"
Check ($r3.Code -eq 0) "Code de sortie 0 (obtenu : $($r3.Code))"
$s2 = Get-Status
Check ($s2.Overall -eq 'Unprotected') "Verdict : Unprotected (obtenu : $($s2.Overall))"
Check (@($s2.Legacy).Count -eq 0) 'Aucun résidu v2 après restauration'

Out-Line ''
Out-Line '== 6. Comparaison avec l''état initial'
$after = Get-Snapshot
foreach ($k in $before.Keys) {
    $same = "$($before[$k])" -ceq "$($after[$k])"
    if ($same) { Check $true "$k identique" }
    else { Check $false "$k différent :`n         avant : $($before[$k])`n         après : $($after[$k])" }
}

Out-Line ''
Out-Line "  Résultat : $Script:Pass réussi(s), $Script:Fail échec(s)"
Out-Line "  Journal du moteur : $env:ProgramData\EdgeManager\Logs\EdgeManager.log"
exit $Script:Fail
