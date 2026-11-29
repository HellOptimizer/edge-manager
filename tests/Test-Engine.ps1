<#
    Tests automatiques du moteur Edge Manager (aucun droit administrateur requis).
    Le registre est testé dans HKCU\Software\EdgeManagerSelfTest et le fichier hosts
    sur une copie temporaire : le système n'est jamais modifié.
#>
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
. (Join-Path $root 'edge.ps1')

$Script:Failures = 0
$Script:Passed = 0
function Assert-That([bool]$Condition, [string]$Name) {
    if ($Condition) { $Script:Passed++; Write-Host "  [PASS] $Name" -ForegroundColor Green }
    else { $Script:Failures++; Write-Host "  [FAIL] $Name" -ForegroundColor Red }
}

$testRoot = 'Software\EdgeManagerSelfTest'
$tmp = Join-Path $env:TEMP ("emtest_" + [guid]::NewGuid().ToString('N').Substring(0, 6))
New-Item -ItemType Directory -Path $tmp | Out-Null
$Script:LogFile = Join-Path $tmp 'test.log'
$Script:MarkerHive = 'HKCU'
$Script:MarkerKey = "$testRoot\Marker"
$Script:AllowedKeyPrefixes = @("$testRoot\Data")
$Script:BackupRoot = Join-Path $tmp 'Backup'

function Reset-TestKey {
    $b = Open-EMBaseKey 'HKCU'
    try { $b.DeleteSubKeyTree($testRoot, $false) } finally { $b.Close() }
}

try {
    Reset-TestKey
    Write-Host "`n== Registre : mémorisation et restauration exactes ==" -ForegroundColor Cyan
    # Valeurs d'origine de types variés
    $b = Open-EMBaseKey 'HKCU'
    $k = $b.CreateSubKey("$testRoot\Data")
    $k.SetValue('DW', 5, 'DWord')
    $k.SetValue('NEG', -1, 'DWord')
    $k.SetValue('SZ', 'bonjour é', 'String')
    $k.SetValue('EXP', '%SystemRoot%\x', 'ExpandString')
    $k.SetValue('MULTI', [string[]]@('a', 'b c'), 'MultiString')
    $k.SetValue('BIN', [byte[]](1, 2, 255), 'Binary')
    $k.SetValue('QW', [long]8589934592, 'QWord')
    $k.SetValue('Other', 'intact', 'String')
    $k.Close(); $b.Close()

    $Script:State = New-EMState
    foreach ($n in 'DW', 'NEG', 'SZ', 'EXP', 'MULTI', 'BIN', 'QW') {
        Set-EMTrackedValue -Module 'Policies' -Hive 'HKCU' -Key "$testRoot\Data" -Name $n -Value 0 -Kind 'DWord'
    }
    Set-EMTrackedValue -Module 'Policies' -Hive 'HKCU' -Key "$testRoot\Data\New\Deep" -Name 'Fresh' -Value 'x' -Kind 'String'
    # Seconde application : ne doit pas écraser l'état d'origine
    Set-EMTrackedValue -Module 'Policies' -Hive 'HKCU' -Key "$testRoot\Data" -Name 'DW' -Value 9 -Kind 'DWord'
    Set-EMTrackedValue -Module 'Block' -Hive 'HKCU' -Key "$testRoot\Data" -Name 'BlockVal' -Value 'dbg' -Kind 'String'

    Assert-That ($Script:State.Registry.Count -eq 9) 'Une seule entrée mémorisée par valeur (9)'
    Assert-That ($Script:State.CreatedKeys.Count -eq 2) 'Sous-clés créées mémorisées (New, New\Deep)'
    Assert-That ((Get-EMRegValue -Hive HKCU -Key "$testRoot\Data" -Name 'DW') -eq 9) 'Valeur appliquée'

    # Persistance puis rechargement (comme un nouveau processus)
    Save-EMState
    $Script:State = Read-EMState
    Assert-That ($Script:State.Registry.Count -eq 9) 'État relu depuis le registre'

    # Restauration partielle : module Block uniquement
    [void](Restore-EMRegistry -ForModules @('Block'))
    Assert-That ($null -eq (Get-EMRegValue -Hive HKCU -Key "$testRoot\Data" -Name 'BlockVal')) 'Restauration ciblée (Block) : valeur créée supprimée'
    Assert-That ((Get-EMRegValue -Hive HKCU -Key "$testRoot\Data" -Name 'DW') -eq 9) 'Restauration ciblée : autres modules intacts'

    [void](Restore-EMRegistry -ForModules @('Policies'))
    $b = Open-EMBaseKey 'HKCU'; $k = $b.OpenSubKey("$testRoot\Data")
    Assert-That ($k.GetValue('DW') -eq 5 -and $k.GetValueKind('DW') -eq 'DWord') 'DWORD restauré (5)'
    Assert-That ($k.GetValue('NEG') -eq -1) 'DWORD 0xFFFFFFFF restauré'
    Assert-That ($k.GetValue('SZ') -eq 'bonjour é' -and $k.GetValueKind('SZ') -eq 'String') 'Chaîne accentuée restaurée avec son type'
    Assert-That ($k.GetValue('EXP', $null, 'DoNotExpandEnvironmentNames') -eq '%SystemRoot%\x' -and $k.GetValueKind('EXP') -eq 'ExpandString') 'REG_EXPAND_SZ restauré sans expansion'
    Assert-That ((@($k.GetValue('MULTI')) -join '|') -eq 'a|b c' -and $k.GetValueKind('MULTI') -eq 'MultiString') 'REG_MULTI_SZ restauré'
    Assert-That ((@($k.GetValue('BIN')) -join ',') -eq '1,2,255' -and $k.GetValueKind('BIN') -eq 'Binary') 'REG_BINARY restauré'
    Assert-That ($k.GetValue('QW') -eq 8589934592 -and $k.GetValueKind('QW') -eq 'QWord') 'REG_QWORD restauré'
    Assert-That ($k.GetValue('Other') -eq 'intact') 'Valeur non gérée laissée intacte'
    Assert-That ($null -eq $k.OpenSubKey('New')) 'Sous-clés créées supprimées'
    $k.Close(); $b.Close()
    Assert-That ($Script:State.Registry.Count -eq 0 -and $Script:State.CreatedKeys.Count -eq 0) 'État vidé après restauration'

    Write-Host "`n== Registre : périmètre autorisé ==" -ForegroundColor Cyan
    $Script:State = New-EMState
    [void]$Script:State.Registry.Add(@{ Module = 'Policies'; Hive = 'HKCU'; Key = "$testRoot\Hors"; Name = 'X'; Existed = $false; Kind = ''; Data = '' })
    $b = Open-EMBaseKey 'HKCU'; $k = $b.CreateSubKey("$testRoot\Hors"); $k.SetValue('X', 1, 'DWord'); $k.Close(); $b.Close()
    [void](Restore-EMRegistry -ForModules @('Policies'))
    Assert-That ((Get-EMRegValue -Hive HKCU -Key "$testRoot\Hors" -Name 'X') -eq 1) 'Entrée hors périmètre ignorée (état falsifié sans effet)'

    Write-Host "`n== Fichier hosts ==" -ForegroundColor Cyan
    $Script:HostsFile = Join-Path $tmp 'hosts'
    $original = @(
        '# Copyright (c) 1993-2009 Microsoft Corp.',
        '127.0.0.1 monsite.local',
        '',
        $Script:HostsV2Begin,
        '127.0.0.1    edge.microsoft.com',
        '127.0.0.1    assets.msn.com',
        $Script:HostsV2End,
        '10.0.0.5 nas.local'
    )
    [IO.File]::WriteAllText($Script:HostsFile, ($original -join "`r`n") + "`r`n", [Text.Encoding]::Default)
    (Get-Item $Script:HostsFile).IsReadOnly = $true

    $h = Read-EMHosts
    Assert-That (Test-EMHostsBlock -Lines $h.Lines -V2) 'Bloc v2 détecté'
    $clean = Remove-EMHostsBlock -Lines $h.Lines -V2Only
    Assert-That (($clean -join '|') -eq '# Copyright (c) 1993-2009 Microsoft Corp.|127.0.0.1 monsite.local||10.0.0.5 nas.local') 'Bloc v2 retiré, entrées utilisateur conservées'

    function ipconfig.exe { }   # neutralise le vidage DNS pendant le test
    $Script:State = New-EMState
    $msg = Invoke-EMApplyHosts
    $after = Read-EMHosts
    Assert-That (Test-EMHostsBlock -Lines $after.Lines) "Bloc v3 écrit ($msg)"
    Assert-That (-not (Test-EMHostsBlock -Lines $after.Lines -V2)) 'Bloc v2 remplacé lors de l''application'
    Assert-That ((Get-Item $Script:HostsFile).IsReadOnly) 'Attribut lecture seule rétabli'
    Assert-That (@($after.Lines | Where-Object { $_ -eq '127.0.0.1 monsite.local' }).Count -eq 1) 'Entrée utilisateur préservée'
    $msg2 = Invoke-EMApplyHosts
    Assert-That (@((Read-EMHosts).Lines | Where-Object { $_ -like '# >>> EdgeManager BEGIN*' }).Count -eq 1) 'Ré-application idempotente (un seul bloc)'
    $undoMsg = Invoke-EMUndoHosts
    $final = (Read-EMHosts).Lines
    Assert-That (-not (Test-EMHostsBlock -Lines $final)) 'Bloc v3 retiré à la restauration'
    Assert-That ((($final | Where-Object { $_ -ne '' }) -join '|') -eq '# Copyright (c) 1993-2009 Microsoft Corp.|127.0.0.1 monsite.local|10.0.0.5 nas.local') 'Fichier hosts identique à l''origine (hors bloc v2)'

    # Restauration à l'octet près lorsque le fichier d'origine ne contenait pas de bloc
    $pristine = "# hosts`r`n127.0.0.1 a.local`r`n`r`n`r`n10.0.0.1  b.local"   # sans saut de ligne final, lignes vides multiples
    (Get-Item $Script:HostsFile).IsReadOnly = $false
    [IO.File]::WriteAllText($Script:HostsFile, $pristine, [Text.Encoding]::Default)
    $Script:State = New-EMState
    New-Item -ItemType Directory -Path $Script:BackupRoot -Force | Out-Null
    [void](Invoke-EMApplyHosts)
    $exactMsg = Invoke-EMUndoHosts
    Assert-That ([IO.File]::ReadAllText($Script:HostsFile, [Text.Encoding]::Default) -ceq $pristine) "Restauration à l'octet près ($exactMsg)"
    # Modification externe entre-temps : seul le bloc est retiré, l'ajout est conservé
    $Script:State = New-EMState
    [void](Invoke-EMApplyHosts)
    Add-Content -Path $Script:HostsFile -Value '192.168.0.9 ajout.local'
    $partialMsg = Invoke-EMUndoHosts
    $txt = [IO.File]::ReadAllText($Script:HostsFile)
    Assert-That ($txt -match 'ajout\.local' -and $txt -notmatch 'EdgeManager') "Modification externe préservée ($partialMsg)"

    # Marqueur de fin manquant : ne doit rien perdre d'autre
    $broken = @('a.local 1', $Script:HostsBegin, '0.0.0.0 edge.microsoft.com', '192.168.1.1 routeur', 'fin')
    $res = Remove-EMHostsBlock -Lines $broken
    Assert-That (($res -join '|') -eq 'a.local 1|192.168.1.1 routeur|fin') 'Marqueur de fin manquant : seules les entrées Edge sont retirées'

    Write-Host "`n== Analyse des paramètres ==" -ForegroundColor Cyan
    $Modules = @('policies,BLOCK')
    Assert-That (((Resolve-EMModules) -join ',') -eq 'Policies,Block') 'Modules « policies,BLOCK » (chaîne unique via -File)'
    $Modules = @('Hosts', 'Policies')
    Assert-That (((Resolve-EMModules) -join ',') -eq 'Policies,Hosts') 'Ordre canonique des modules'
    $Modules = @('Inconnu')
    $threw = $false; try { [void](Resolve-EMModules) } catch { $threw = $true }
    Assert-That $threw 'Module inconnu refusé'
    Remove-Variable -Name Modules, Methods -Force; $Modules = $null; $Methods = 'Advanced'
    Assert-That (((Resolve-EMModules) -join ',') -eq 'Block,Hosts') 'Compatibilité v2 : -Methods Advanced'
    Remove-Variable -Name Methods, Preset -Force; $Methods = $null; $Preset = 'Strict'
    Assert-That (@(Resolve-EMModules).Count -eq 6) 'Profil Strict = 6 modules'
    $Preset = 'Recommended'
    Assert-That (((Resolve-EMModules) -join ',') -eq 'Policies,Block,Shortcuts') 'Profil Recommandé'

    Write-Host "`n== Détection du débogueur IFEO ==" -ForegroundColor Cyan
    Assert-That ((Get-EMDebuggerKind '"C:\Windows\System32\systray.exe"') -eq 'Silent') 'systray.exe = blocage silencieux'
    Assert-That ((Get-EMDebuggerKind '"C:\Program Files\Edge Manager\EdgeManager.exe" --edge-redirect') -eq 'Redirect') 'Redirecteur reconnu'
    Assert-That ((Get-EMDebuggerKind 'C:\Windows\System32\cmd.exe /c exit') -eq 'LegacyV2') 'Blocage v2 reconnu'
    Assert-That ((Get-EMDebuggerKind 'vsjitdebugger.exe') -eq 'Foreign') 'Débogueur tiers reconnu'
    Assert-That ((Get-EMDebuggerPath '"C:\Program Files\Edge Manager\EdgeManager.exe" --edge-redirect') -eq 'C:\Program Files\Edge Manager\EdgeManager.exe') 'Chemin du redirecteur extrait'

    Write-Host "`n== État global (lecture seule, système réel) ==" -ForegroundColor Cyan
    $Script:HostsFile = Join-Path $env:SystemRoot 'System32\drivers\etc\hosts'
    $Script:MarkerHive = 'HKLM'; $Script:MarkerKey = 'SOFTWARE\EdgeManager'
    $s = Get-EMStatus
    Assert-That ($s.Modules.Count -eq 6) 'Six modules évalués'
    Assert-That ($s.Overall -in @('Protected', 'Partial', 'Unprotected')) "Verdict global : $($s.Overall)"
    Assert-That ([bool]$s.DefaultBrowser.Name) "Navigateur par défaut : $($s.DefaultBrowser.Name)"
    Assert-That ($null -ne (ConvertTo-Json $s -Depth 5)) 'Sérialisation JSON'
}
finally {
    Reset-TestKey
    Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue
}

Write-Host ''
$color = if ($Script:Failures -eq 0) { 'Green' } else { 'Red' }
Write-Host "  Résultat : $Script:Passed réussi(s), $Script:Failures échec(s)" -ForegroundColor $color
exit $Script:Failures
