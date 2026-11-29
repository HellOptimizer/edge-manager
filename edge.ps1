<#
.SYNOPSIS
    Edge Manager 3.0 - Gestionnaire avancé de Microsoft Edge (Hell Optimizer · helloptimizer.fr)

.DESCRIPTION
    Désactive, restaure et audite Microsoft Edge (Stable, Beta, Dev, Canary) sous
    Windows 10 et 11, de manière fiable et entièrement réversible.

    Chaque modification est mémorisée avec sa valeur d'origine : la restauration
    remet le système exactement dans l'état où il se trouvait avant.

    MODULES
      Policies   Stratégies officielles (GPO) : bloque l'installation et les mises à jour
                 d'Edge (WebView2 n'est PAS affecté), coupe le démarrage anticipé, le mode
                 arrière-plan, la télémétrie et les incitations « navigateur par défaut ».
      Block      Empêche l'exécution de msedge.exe (Image File Execution Options), avec
                 redirection optionnelle des liens vers le navigateur par défaut.
      Shortcuts  Retire (et sauvegarde) les raccourcis Edge du Bureau et du menu Démarrer.
      Tasks      Désactive les tâches planifiées Microsoft Edge Update.
      Services   Désactive les services Microsoft Edge Update et Edge Elevation.
      Hosts      Bloque les serveurs de mise à jour et de services d'Edge (fichier hosts).

    PROFILS
      Recommended  Policies, Block, Shortcuts
      Strict       Tous les modules (suspend aussi les mises à jour automatiques de WebView2)

.PARAMETER Action
    Menu (défaut, interactif) | Status | Disable | Enable | Repair | CleanUserData

.PARAMETER Preset
    Recommended (défaut) | Strict

.PARAMETER Modules
    Liste explicite de modules (remplace -Preset). Exemple : -Modules Policies,Block

.PARAMETER Methods
    Compatibilité v2 : All | Registry | Tasks | Service | Advanced

.PARAMETER RedirectorSource
    Chemin d'EdgeManager.exe. Active la redirection des liens Edge vers le navigateur par défaut.

.PARAMETER SearchEngine
    Moteur utilisé pour les recherches Windows redirigées :
    bing | google | duckduckgo | qwant | ecosia | brave

.PARAMETER RestorePoint
    Crée un point de restauration système avant toute modification.

.PARAMETER Json
    Avec -Action Status : sortie JSON (supervision, inventaire, scripts).

.PARAMETER Silent
    Aucune question ni pause (déploiement GPO / Intune / RMM).
    Codes de sortie : 0 succès, 1 échec, 2 succès partiel, 3 droits insuffisants.

.PARAMETER Force
    Supprime la demande de confirmation (CleanUserData).

.EXAMPLE
    .\edge.ps1
    Ouvre le menu interactif.

.EXAMPLE
    .\edge.ps1 -Action Disable -Silent
    Désactive Edge avec le profil recommandé, sans interaction.

.EXAMPLE
    .\edge.ps1 -Action Disable -Preset Strict

.EXAMPLE
    .\edge.ps1 -Action Enable
    Restaure Edge exactement dans son état d'origine.

.EXAMPLE
    .\edge.ps1 -Action Status -Json

.NOTES
    Version   : 3.0.0
    Systèmes  : Windows 10 / Windows 11 (x64, ARM64)
    Prérequis : Windows PowerShell 5.1 - droits administrateur pour les modifications
#>

[CmdletBinding()]
param(
    [ValidateSet('Menu', 'Status', 'Disable', 'Enable', 'Repair', 'CleanUserData')]
    [string]$Action = 'Menu',

    [ValidateSet('Recommended', 'Strict')]
    [string]$Preset = 'Recommended',

    [string[]]$Modules,

    [ValidateSet('All', 'Registry', 'Tasks', 'Service', 'Advanced')]
    [string]$Methods,

    [string]$RedirectorSource,

    [ValidateSet('bing', 'google', 'duckduckgo', 'qwant', 'ecosia', 'brave')]
    [string]$SearchEngine = 'bing',

    [switch]$RestorePoint,
    [switch]$Json,
    [switch]$Silent,
    [switch]$Force,
    [string]$LogPath,
    [switch]$PauseAtEnd,

    # Réservé à EdgeManager.exe (interface graphique / ligne de commande intégrée)
    [object]$Bridge
)

Set-StrictMode -Off
$ErrorActionPreference = 'Stop'

# ═══════════════════════════════════════════════════════════════════════════
#   CONFIGURATION
# ═══════════════════════════════════════════════════════════════════════════

$Script:EngineVersion   = '3.0.0'
$Script:DataRoot        = Join-Path $env:ProgramData 'EdgeManager'
$Script:BackupRoot      = Join-Path $Script:DataRoot 'Backup'
$Script:LogFile         = if ($LogPath) { $LogPath } else { Join-Path $Script:DataRoot 'Logs\EdgeManager.log' }
$Script:MarkerHive      = 'HKLM'
$Script:MarkerKey       = 'SOFTWARE\EdgeManager'
$Script:HostsFile       = Join-Path $env:SystemRoot 'System32\drivers\etc\hosts'
$Script:ProgramFilesDir = if ($env:ProgramW6432) { $env:ProgramW6432 } else { $env:ProgramFiles }
$Script:RedirectorDir   = Join-Path $Script:ProgramFilesDir 'Edge Manager'
$Script:SilentBlocker   = Join-Path $env:SystemRoot 'System32\systray.exe'
$Script:IfeoKey         = 'SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options'
$Script:IfeoKey32       = 'SOFTWARE\WOW6432Node\Microsoft\Windows NT\CurrentVersion\Image File Execution Options'
$Script:Is64BitOS       = [Environment]::Is64BitOperatingSystem
$Script:State           = $null

$Script:AllModules = @('Policies', 'Block', 'Shortcuts', 'Tasks', 'Services', 'Hosts')
$Script:Presets = @{
    Recommended = @('Policies', 'Block', 'Shortcuts')
    Strict      = @('Policies', 'Block', 'Shortcuts', 'Tasks', 'Services', 'Hosts')
}
$Script:ModuleTitles = @{
    Policies  = 'Stratégies de groupe'
    Block     = "Blocage de l'exécution"
    Shortcuts = 'Raccourcis'
    Tasks     = 'Tâches planifiées'
    Services  = 'Services'
    Hosts     = 'Blocage réseau (hosts)'
    Legacy    = 'Résidus de la v2'
    Data      = 'Données de navigation'
}

# Identifiants Microsoft Edge Update (stratégies officielles EdgeUpdate)
$Script:EdgeChannels = [ordered]@{
    Stable = '{56EB18F8-B008-4CBD-B6D2-8C97FE7E9062}'
    Beta   = '{2CD8A007-E189-409D-A2C8-9AF4EF3C72AA}'
    Dev    = '{0D50BFEC-CD6A-4F9A-964C-C7416E3ACB10}'
    Canary = '{65C35B14-6C1D-4122-AC46-7148CC9D6497}'
}
$Script:WebView2Guid        = '{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'
$Script:EdgeUpdatePolicyKey = 'SOFTWARE\Policies\Microsoft\EdgeUpdate'
$Script:EdgePolicyKey       = 'SOFTWARE\Policies\Microsoft\Edge'

# Stratégies Edge (noms officiels, documentés par Microsoft)
$Script:EdgePolicies = [ordered]@{
    StartupBoostEnabled             = 0   # Pas de démarrage anticipé à l'ouverture de session
    BackgroundModeEnabled           = 0   # Pas d'exécution en arrière-plan
    HideFirstRunExperience          = 1   # Pas d'assistant de premier lancement
    AutoImportAtFirstRun            = 4   # Pas d'import automatique des données des autres navigateurs
    DefaultBrowserSettingEnabled    = 0   # Edge ne réclame plus d'être navigateur par défaut
    DiagnosticData                  = 0   # Télémétrie désactivée
    PersonalizationReportingEnabled = 0
    UserFeedbackAllowed             = 0
    EdgeShoppingAssistantEnabled    = 0
    HubsSidebarEnabled              = 0
    ShowMicrosoftRewards            = 0
}

$Script:EdgeServices = @('edgeupdate', 'edgeupdatem', 'MicrosoftEdgeElevationService')

# Démarrage Windows par défaut, utilisé quand aucune valeur d'origine n'a été mémorisée
$Script:ServiceDefaults = @{
    edgeupdate                    = 'delayed-auto'
    edgeupdatem                   = 'demand'
    MicrosoftEdgeElevationService = 'demand'
}
$Script:TaskPatterns = @('MicrosoftEdgeUpdate*', '*Edge*Update*')

$Script:HostsDomains = @(
    'msedge.api.cdp.microsoft.com'
    'msedge.b.tlu.dl.delivery.mp.microsoft.com'
    'msedge.f.tlu.dl.delivery.mp.microsoft.com'
    'msedge.sf.dl.delivery.mp.microsoft.com'
    'edge.microsoft.com'
    'edgeassetservice.azureedge.net'
    'edgeservices.bing.com'
)
# Domaines écrits par la v2 (nettoyés lors de la migration)
$Script:HostsDomainsV2 = @(
    'msedge.api.cdp.microsoft.com', 'edge.microsoft.com', 'edgeassetservice.azureedge.net', 'msedgeextensions.com',
    'edgeservices.bing.com', 'assets.msn.com', 'edgeassetservice.azurewebsites.net', 'iecvlist.microsoft.com'
)
$Script:HostsBegin   = '# >>> EdgeManager BEGIN (bloc gere par Edge Manager - ne pas modifier)'
$Script:HostsEnd     = '# <<< EdgeManager END'
$Script:HostsV2Begin = '# === Edge Manager Block ==='
$Script:HostsV2End   = '# === End Edge Manager Block ==='

# Valeurs écrites par la v2 (nettoyées lors de la migration)
$Script:V2EdgePolicyNames = @(
    'HideFirstRunExperience', 'StartupBoostEnabled', 'BackgroundModeEnabled', 'EdgePreloadEnabled',
    'DefaultBrowserSettingEnabled', 'EdgeAssetDeliveryServiceEnabled', 'EdgeCollectionsEnabled',
    'EdgeShoppingAssistantEnabled', 'EdgeEnhanceImagesEnabled', 'PersonalizationReportingEnabled',
    'DiagnosticData', 'UserFeedbackAllowed'
)
$Script:V2UpdateValueNames = @('UpdateDefault', 'InstallDefault', 'AutoUpdateCheckPeriodMinutes')
$Script:V2IfeoExecutables  = @('msedge.exe', 'MicrosoftEdge.exe', 'MicrosoftEdgeCP.exe', 'MicrosoftEdgeSH.exe')

# Seules ces clés peuvent être modifiées lors d'une restauration (défense en profondeur)
$Script:AllowedKeyPrefixes = @(
    $Script:EdgePolicyKey
    $Script:EdgeUpdatePolicyKey
    "$Script:IfeoKey\msedge.exe"
    "$Script:IfeoKey32\msedge.exe"
)

$Script:BrowserNames = [ordered]@{
    'MSEdge'        = 'Microsoft Edge'
    'ChromeHTML'    = 'Google Chrome'
    'ChromeBHTML'   = 'Google Chrome Beta'
    'ChromeSSHTM'   = 'Google Chrome Canary'
    'ChromiumHTM'   = 'Chromium'
    'BraveHTML'     = 'Brave'
    'BraveBHTML'    = 'Brave Beta'
    'FirefoxURL'    = 'Mozilla Firefox'
    'FirefoxHTML'   = 'Mozilla Firefox'
    'OperaGX'       = 'Opera GX'
    'Opera'         = 'Opera'
    'VivaldiHTM'    = 'Vivaldi'
    'LibreWolf'     = 'LibreWolf'
    'WaterfoxURL'   = 'Waterfox'
    'FloorpHTML'    = 'Floorp'
    'ZenHTML'       = 'Zen Browser'
    'TorBrowserURL' = 'Tor Browser'
    'IE.HTTP'       = 'Internet Explorer'
}

# ═══════════════════════════════════════════════════════════════════════════
#   JOURNAL ET AFFICHAGE
# ═══════════════════════════════════════════════════════════════════════════

function Add-EMLogLine {
    param([string]$Line)
    $dir = Split-Path -Path $Script:LogFile -Parent
    if (-not (Test-Path -LiteralPath $dir)) { [void](New-Item -ItemType Directory -Path $dir -Force) }
    # Rotation simple : au-delà de 2 Mo, le journal précédent est conservé sous l'extension .old
    if ((Test-Path -LiteralPath $Script:LogFile) -and ((Get-Item -LiteralPath $Script:LogFile).Length -gt 2MB)) {
        Move-Item -LiteralPath $Script:LogFile -Destination ($Script:LogFile + '.old') -Force
    }
    [IO.File]::AppendAllText($Script:LogFile, $Line + "`r`n", [Text.Encoding]::UTF8)
}

function Write-EMLog {
    param(
        [Parameter(Mandatory = $true)][AllowEmptyString()][string]$Message,
        [ValidateSet('INFO', 'OK', 'WARN', 'ERROR', 'STEP', 'DEBUG')][string]$Level = 'INFO'
    )
    $line = '{0} [{1,-5}] {2}' -f (Get-Date -Format 'yyyy-MM-dd HH:mm:ss'), $Level, $Message
    # Un journal impossible à écrire ne doit jamais interrompre l'action en cours
    try { Add-EMLogLine $line } catch { }

    if ($Bridge) {
        if ($Level -ne 'DEBUG') {
            try { $Bridge.Log($Level, $Message) } catch { }
        }
        return
    }
    if ($Silent -or $Json -or $Level -eq 'DEBUG') { return }

    switch ($Level) {
        'STEP' {
            Write-Host ''
            Write-Host "  $Message" -ForegroundColor Cyan
        }
        'OK' {
            Write-Host '   [OK] ' -ForegroundColor Green -NoNewline
            Write-Host $Message
        }
        'WARN' {
            Write-Host '   [!]  ' -ForegroundColor Yellow -NoNewline
            Write-Host $Message -ForegroundColor Yellow
        }
        'ERROR' {
            Write-Host '   [X]  ' -ForegroundColor Red -NoNewline
            Write-Host $Message -ForegroundColor Red
        }
        default { Write-Host "        $Message" -ForegroundColor Gray }
    }
}

function Set-EMProgress {
    param([int]$Percent, [string]$Text)
    if ($Bridge) {
        try { $Bridge.Progress($Percent, $Text) } catch { }
    }
}

function Test-EMAdmin {
    $id = [Security.Principal.WindowsIdentity]::GetCurrent()
    return (New-Object Security.Principal.WindowsPrincipal($id)).IsInRole(
        [Security.Principal.WindowsBuiltInRole]::Administrator)
}

function Assert-EMAdmin {
    if (-not (Test-EMAdmin)) { throw 'Droits administrateur requis pour cette action.' }
}

function Invoke-EMNative {
    param([string]$File, [string[]]$Arguments)
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $output = & $File @Arguments 2>&1 | Out-String
        return [pscustomobject]@{ ExitCode = $LASTEXITCODE; Output = $output.Trim() }
    } finally {
        $ErrorActionPreference = $previous
    }
}

function Initialize-EMDataRoot {
    foreach ($dir in @($Script:DataRoot, $Script:BackupRoot)) {
        if (-not (Test-Path -LiteralPath $dir)) { [void](New-Item -ItemType Directory -Path $dir -Force) }
    }
    # Dossier réservé aux administrateurs : empêche un utilisateur standard d'y déposer des fichiers
    try {
        $acl = Get-Acl -LiteralPath $Script:DataRoot
        if (-not $acl.AreAccessRulesProtected) {
            # Racine : Administrateurs et SYSTEM en contrôle total, Utilisateurs en lecture seule (journal consultable)
            [void](Invoke-EMNative 'icacls.exe' @($Script:DataRoot, '/inheritance:r',
                '/grant:r', '*S-1-5-32-544:(OI)(CI)F', '*S-1-5-18:(OI)(CI)F', '*S-1-5-32-545:(OI)(CI)RX', '/C', '/Q'))
        }
        # Le contenu doit hériter de ces droits (corrige aussi un dossier sécurisé par une version antérieure)
        $children = @(Get-ChildItem -LiteralPath $Script:DataRoot -Recurse -Force -ErrorAction SilentlyContinue | Select-Object -First 200)
        $broken = $false
        foreach ($c in $children) {
            try {
                if ((Get-Acl -LiteralPath $c.FullName).AreAccessRulesProtected) {
                    $broken = $true
                    break
                }
            } catch {
                $broken = $true
                break
            }
        }
        if ($broken -or -not $acl.AreAccessRulesProtected) {
            if ($children.Count -gt 0) {
                [void](Invoke-EMNative 'icacls.exe' @((Join-Path $Script:DataRoot '*'), '/reset', '/T', '/C', '/Q'))
            }
        }
    } catch {
        Write-EMLog "Sécurisation du dossier de données impossible : $($_.Exception.Message)" DEBUG
    }
}

# ═══════════════════════════════════════════════════════════════════════════
#   REGISTRE (vue 64 bits explicite, quel que soit l'hôte PowerShell)
# ═══════════════════════════════════════════════════════════════════════════

function Open-EMBaseKey {
    param([string]$Hive = 'HKLM')
    $h = if ($Hive -eq 'HKCU') {
        [Microsoft.Win32.RegistryHive]::CurrentUser
    } else {
        [Microsoft.Win32.RegistryHive]::LocalMachine
    }
    return [Microsoft.Win32.RegistryKey]::OpenBaseKey($h, [Microsoft.Win32.RegistryView]::Registry64)
}

function Test-EMRegKey {
    param([string]$Hive = 'HKLM', [string]$Key)
    $base = Open-EMBaseKey $Hive
    try {
        $k = $base.OpenSubKey($Key, $false)
        if ($k) {
            $k.Close()
            return $true
        }
        return $false
    } catch [System.Security.SecurityException] {
        return $true   # la clé existe mais n'est pas lisible
    } finally {
        $base.Close()
    }
}

function Get-EMRegValue {
    param([string]$Hive = 'HKLM', [string]$Key, [string]$Name)
    $base = Open-EMBaseKey $Hive
    try {
        $k = $base.OpenSubKey($Key, $false)
        if (-not $k) { return $null }
        try {
            return $k.GetValue($Name, $null, [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
        } finally {
            $k.Close()
        }
    } catch {
        return $null
    } finally {
        $base.Close()
    }
}

function Get-EMRegKeyInfo {
    param([string]$Hive = 'HKLM', [string]$Key)
    $base = Open-EMBaseKey $Hive
    try {
        $k = $base.OpenSubKey($Key, $false)
        if (-not $k) { return $null }
        try {
            return [pscustomobject]@{ ValueNames = @($k.GetValueNames()); SubKeyNames = @($k.GetSubKeyNames()) }
        } finally {
            $k.Close()
        }
    } catch {
        return $null
    } finally {
        $base.Close()
    }
}

function Remove-EMRegValue {
    param([string]$Hive = 'HKLM', [string]$Key, [string]$Name)
    $base = Open-EMBaseKey $Hive
    try {
        $k = $base.OpenSubKey($Key, $true)
        if (-not $k) { return $false }
        try {
            if (@($k.GetValueNames()) -notcontains $Name) { return $false }
            $k.DeleteValue($Name, $false)
            return $true
        } finally {
            $k.Close()
        }
    } finally {
        $base.Close()
    }
}

function Remove-EMKeyIfEmpty {
    param([string]$Hive = 'HKLM', [string]$Key)
    $base = Open-EMBaseKey $Hive
    try {
        $k = $base.OpenSubKey($Key, $false)
        if (-not $k) { return $false }
        $empty = ($k.ValueCount -eq 0 -and $k.SubKeyCount -eq 0)
        $k.Close()
        if ($empty) {
            $base.DeleteSubKey($Key, $false)
            return $true
        }
        return $false
    } catch {
        return $false
    } finally {
        $base.Close()
    }
}

function ConvertTo-EMData {
    param($Kind, $Data)
    switch ([string]$Kind) {
        'Binary'      { return [Convert]::ToBase64String([byte[]]$Data) }
        'MultiString' { return (@($Data) -join [string][char]0) }
        default       { return [string]$Data }
    }
}

function ConvertFrom-EMData {
    param([string]$Kind, [string]$Data)
    # La virgule unaire renvoie les tableaux tels quels : sans elle, PowerShell les déroulerait
    switch ($Kind) {
        'DWord'       { return [int]$Data }
        'QWord'       { return [long]$Data }
        'Binary'      { return , ([Convert]::FromBase64String($Data)) }
        'MultiString' { return , ([string[]]($Data -split [string][char]0)) }
        default       { return $Data }
    }
}

function Find-EMRegEntry {
    param([string]$Hive, [string]$Key, [string]$Name)
    foreach ($e in $Script:State.Registry) {
        if ($e.Hive -eq $Hive -and $e.Key -eq $Key -and $e.Name -eq $Name) { return $e }
    }
    return $null
}

# Mémorise les sous-clés qui n'existent pas encore, pour pouvoir les supprimer à la restauration
function Register-EMCreatedKeys {
    param([string]$Module, [string]$Hive, [string]$Key)
    $parts = $Key -split '\\'
    for ($i = 1; $i -le $parts.Count; $i++) {
        $sub = ($parts[0..($i - 1)]) -join '\'
        if (Test-EMRegKey -Hive $Hive -Key $sub) { continue }
        for ($j = $i; $j -le $parts.Count; $j++) {
            $path = ($parts[0..($j - 1)]) -join '\'
            $known = $false
            foreach ($c in $Script:State.CreatedKeys) {
                if ($c.Hive -eq $Hive -and $c.Key -eq $path) {
                    $known = $true
                    break
                }
            }
            if (-not $known) { [void]$Script:State.CreatedKeys.Add(@{ Module = $Module; Hive = $Hive; Key = $path }) }
        }
        break
    }
}

# Écrit une valeur en mémorisant l'état d'origine (une seule fois, à la première modification)
function Set-EMTrackedValue {
    param(
        [string]$Module, [string]$Hive = 'HKLM', [string]$Key, [string]$Name,
        $Value, [string]$Kind = 'DWord'
    )
    Register-EMCreatedKeys -Module $Module -Hive $Hive -Key $Key
    $base = Open-EMBaseKey $Hive
    try {
        $k = $base.CreateSubKey($Key)
        if (-not $k) { throw "Impossible d'ouvrir la clé $Hive\$Key" }
        try {
            if (-not (Find-EMRegEntry -Hive $Hive -Key $Key -Name $Name)) {
                $exists = @($k.GetValueNames()) -contains $Name
                $entry = @{
                    Module  = $Module
                    Hive    = $Hive
                    Key     = $Key
                    Name    = $Name
                    Existed = $exists
                    Kind    = ''
                    Data    = ''
                }
                if ($exists) {
                    $kindNow = $k.GetValueKind($Name)
                    $entry.Kind = [string]$kindNow
                    $entry.Data = ConvertTo-EMData $kindNow ($k.GetValue($Name, $null,
                            [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames))
                }
                [void]$Script:State.Registry.Add($entry)
            }
            $k.SetValue($Name, $Value, [Microsoft.Win32.RegistryValueKind]$Kind)
        } finally {
            $k.Close()
        }
    } finally {
        $base.Close()
    }
}

function Test-EMAllowedKey {
    param([string]$Key)
    foreach ($p in $Script:AllowedKeyPrefixes) {
        if ($Key -eq $p -or $Key.StartsWith($p + '\', [StringComparison]::OrdinalIgnoreCase)) { return $true }
    }
    return $false
}

# Remet les valeurs d'origine des modules indiqués (ordre inverse des modifications)
function Restore-EMRegistry {
    param([string[]]$ForModules)
    $count = 0
    $entries = @($Script:State.Registry | Where-Object { $ForModules -contains $_.Module })
    [array]::Reverse($entries)
    foreach ($e in $entries) {
        if (-not (Test-EMAllowedKey $e.Key)) {
            Write-EMLog "Entrée ignorée (hors périmètre autorisé) : $($e.Key)" WARN
            $Script:State.Registry.Remove($e)
            continue
        }
        $base = Open-EMBaseKey $e.Hive
        try {
            $k = $base.OpenSubKey($e.Key, $true)
            if ($k) {
                try {
                    if ($e.Existed) {
                        $k.SetValue($e.Name, (ConvertFrom-EMData $e.Kind $e.Data),
                            [Microsoft.Win32.RegistryValueKind]$e.Kind)
                    } else {
                        $k.DeleteValue($e.Name, $false)
                    }
                    $count++
                } finally {
                    $k.Close()
                }
            }
        } finally {
            $base.Close()
        }
        $Script:State.Registry.Remove($e)
    }
    $keys = @($Script:State.CreatedKeys | Where-Object { $ForModules -contains $_.Module } |
              Sort-Object -Property @{ Expression = { $_.Key.Length } } -Descending)
    foreach ($c in $keys) {
        if (Test-EMAllowedKey $c.Key) { [void](Remove-EMKeyIfEmpty -Hive $c.Hive -Key $c.Key) }
        $Script:State.CreatedKeys.Remove($c)
    }
    return $count
}

# ═══════════════════════════════════════════════════════════════════════════
#   ÉTAT PERSISTANT (HKLM\SOFTWARE\EdgeManager - modifiable par les administrateurs uniquement)
# ═══════════════════════════════════════════════════════════════════════════

function New-EMState {
    return @{
        Version     = $Script:EngineVersion
        Modules     = [System.Collections.ArrayList]::new()
        Registry    = [System.Collections.ArrayList]::new()
        CreatedKeys = [System.Collections.ArrayList]::new()
        Services    = [System.Collections.ArrayList]::new()
        Tasks       = [System.Collections.ArrayList]::new()
        Shortcuts   = [System.Collections.ArrayList]::new()
        Hosts       = $null
        Redirector  = $null
    }
}

function Read-EMState {
    $s = New-EMState
    $raw = Get-EMRegValue -Hive $Script:MarkerHive -Key $Script:MarkerKey -Name 'State'
    if (-not $raw) { return $s }
    try {
        $o = ConvertFrom-Json -InputObject ([string]$raw)
    } catch {
        Write-EMLog "État enregistré illisible : il est ignoré." WARN
        return $s
    }

    # Chaque champ relu est retypé et les modules inconnus sont écartés : l'état ne doit pas être pris tel quel
    foreach ($m in @($o.Modules)) {
        if ($m -and $Script:AllModules -contains [string]$m) { [void]$s.Modules.Add([string]$m) }
    }
    foreach ($e in @($o.Registry)) {
        if ($e) {
            [void]$s.Registry.Add(@{
                Module  = [string]$e.Module
                Hive    = [string]$e.Hive
                Key     = [string]$e.Key
                Name    = [string]$e.Name
                Existed = [bool]$e.Existed
                Kind    = [string]$e.Kind
                Data    = [string]$e.Data
            })
        }
    }
    foreach ($e in @($o.CreatedKeys)) {
        if ($e) {
            [void]$s.CreatedKeys.Add(@{ Module = [string]$e.Module; Hive = [string]$e.Hive; Key = [string]$e.Key })
        }
    }
    foreach ($e in @($o.Services)) {
        if ($e) {
            [void]$s.Services.Add(@{
                Name      = [string]$e.Name
                StartMode = [string]$e.StartMode
                Delayed   = $(if ($null -eq $e.Delayed) { $null } else { [string]$e.Delayed })
            })
        }
    }
    foreach ($e in @($o.Tasks)) {
        if ($e) { [void]$s.Tasks.Add(@{ Path = [string]$e.Path; Enabled = [bool]$e.Enabled }) }
    }
    foreach ($e in @($o.Shortcuts)) {
        if ($e) { [void]$s.Shortcuts.Add(@{ Original = [string]$e.Original; Backup = [string]$e.Backup }) }
    }
    if ($o.Hosts) { $s.Hosts = @{ Applied = [bool]$o.Hosts.Applied; Backup = [string]$o.Hosts.Backup } }
    if ($o.Redirector) { $s.Redirector = @{ Path = [string]$o.Redirector.Path } }
    return $s
}

function Set-EMMarkerValue {
    param([string]$Name, $Value, [string]$Kind = 'String')
    $base = Open-EMBaseKey $Script:MarkerHive
    try {
        $k = $base.CreateSubKey($Script:MarkerKey)
        try {
            $k.SetValue($Name, $Value, [Microsoft.Win32.RegistryValueKind]$Kind)
        } finally {
            $k.Close()
        }
    } finally {
        $base.Close()
    }
}

function Save-EMState {
    $Script:State.Version = $Script:EngineVersion
    Set-EMMarkerValue -Name 'State' -Value (ConvertTo-Json -InputObject $Script:State -Depth 6 -Compress)
}

function Remove-EMMarker {
    $base = Open-EMBaseKey $Script:MarkerHive
    try {
        $base.DeleteSubKeyTree($Script:MarkerKey, $false)
    } finally {
        $base.Close()
    }
}

# ═══════════════════════════════════════════════════════════════════════════
#   DÉTECTION
# ═══════════════════════════════════════════════════════════════════════════

function Get-EMEdgeInstall {
    $pf86 = ${env:ProgramFiles(x86)}
    $pf = $Script:ProgramFilesDir
    $candidates = @(
        @('Stable', "$pf86\Microsoft\Edge\Application\msedge.exe"),
        @('Stable', "$pf\Microsoft\Edge\Application\msedge.exe"),
        @('Beta',   "$pf86\Microsoft\Edge Beta\Application\msedge.exe"),
        @('Beta',   "$pf\Microsoft\Edge Beta\Application\msedge.exe"),
        @('Dev',    "$pf86\Microsoft\Edge Dev\Application\msedge.exe"),
        @('Dev',    "$pf\Microsoft\Edge Dev\Application\msedge.exe"),
        @('Canary', "$env:LOCALAPPDATA\Microsoft\Edge SxS\Application\msedge.exe")
    )
    $found = @()
    foreach ($c in $candidates) {
        # Variable d'environnement absente : le chemin commence alors par « \ » et il est ignoré
        if ($c[1] -and -not $c[1].StartsWith('\') -and (Test-Path -LiteralPath $c[1])) {
            $version = ''
            try { $version = (Get-Item -LiteralPath $c[1]).VersionInfo.ProductVersion } catch { }
            $found += [pscustomobject]@{ Channel = $c[0]; Version = $version; Path = $c[1] }
        }
    }
    $primary = $found | Select-Object -First 1
    return [pscustomobject]@{
        Installed = ($found.Count -gt 0)
        Version   = $(if ($primary) { $primary.Version } else { '' })
        Channels  = (@($found | ForEach-Object { $_.Channel } | Select-Object -Unique) -join ', ')
        Path      = $(if ($primary) { $primary.Path } else { '' })
    }
}

function Get-EMWebView2 {
    $v = Get-EMRegValue -Key "SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\$Script:WebView2Guid" -Name 'pv'
    if (-not $v) { $v = Get-EMRegValue -Key "SOFTWARE\Microsoft\EdgeUpdate\Clients\$Script:WebView2Guid" -Name 'pv' }
    if (-not $v) { $v = Get-EMRegValue -Hive 'HKCU' -Key "Software\Microsoft\EdgeUpdate\Clients\$Script:WebView2Guid" -Name 'pv' }
    $installed = [bool]($v -and $v -ne '0.0.0.0')
    return [pscustomobject]@{ Installed = $installed; Version = $(if ($installed) { [string]$v } else { '' }) }
}

function Get-EMDefaultBrowser {
    $progId = ''
    foreach ($sub in @('UserChoiceLatest\ProgId', 'UserChoice')) {
        $v = Get-EMRegValue -Hive 'HKCU' -Key "Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\$sub" -Name 'ProgId'
        if ($v) {
            $progId = [string]$v
            break
        }
    }
    $name = ''
    if ($progId) {
        foreach ($prefix in $Script:BrowserNames.Keys) {
            if ($progId.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase)) {
                $name = $Script:BrowserNames[$prefix]
                break
            }
        }
        if (-not $name) {
            $app = Get-EMRegValue -Hive 'HKCU' -Key "Software\Classes\$progId\Application" -Name 'ApplicationName'
            if (-not $app) { $app = Get-EMRegValue -Key "SOFTWARE\Classes\$progId\Application" -Name 'ApplicationName' }
            $name = if ($app -and -not ([string]$app).StartsWith('@')) { [string]$app } else { $progId }
        }
    }
    $isEdge = [bool]($progId -and ($progId -like 'MSEdge*' -or $progId -like 'AppX90nv6nhay5n6a98fnetv7tpk64pp35es*'))
    return [pscustomobject]@{ ProgId = $progId; Name = $name; IsEdge = $isEdge }
}

function Get-EMEdgeProcesses {
    return @(Get-Process -Name 'msedge' -ErrorAction SilentlyContinue)
}

function Stop-EMEdgeProcesses {
    $procs = Get-EMEdgeProcesses
    if ($procs.Count -eq 0) { return 0 }
    foreach ($p in $procs) {
        try { $p.Kill() } catch { }
    }
    $deadline = (Get-Date).AddSeconds(8)
    while ((Get-EMEdgeProcesses).Count -gt 0 -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 250 }
    return $procs.Count
}

function Get-EMOsName {
    try {
        $os = Get-CimInstance -ClassName Win32_OperatingSystem -ErrorAction Stop
        $display = Get-EMRegValue -Key 'SOFTWARE\Microsoft\Windows NT\CurrentVersion' -Name 'DisplayVersion'
        $name = ($os.Caption -replace '^Microsoft\s+', '').Trim()
        if ($display) { $name += " $display" }
        return "$name (build $($os.BuildNumber))"
    } catch {
        return [Environment]::OSVersion.VersionString
    }
}

# ═══════════════════════════════════════════════════════════════════════════
#   MODULE 1 : STRATÉGIES DE GROUPE
# ═══════════════════════════════════════════════════════════════════════════

function Get-EMPolicyDefinitions {
    $list = @()
    foreach ($guid in $Script:EdgeChannels.Values) {
        foreach ($prefix in @('Install', 'Update', 'CreateDesktopShortcut')) {
            $list += [pscustomobject]@{ Key = $Script:EdgeUpdatePolicyKey; Name = "$prefix$guid"; Value = 0 }
        }
    }
    foreach ($name in $Script:EdgePolicies.Keys) {
        $list += [pscustomobject]@{ Key = $Script:EdgePolicyKey; Name = $name; Value = [int]$Script:EdgePolicies[$name] }
    }
    return $list
}

function Invoke-EMApplyPolicies {
    $defs = @(Get-EMPolicyDefinitions)
    foreach ($d in $defs) {
        Set-EMTrackedValue -Module 'Policies' -Key $d.Key -Name $d.Name -Value ([int]$d.Value) -Kind 'DWord'
    }
    return "$($defs.Count) stratégies appliquées (installation et mises à jour d'Edge bloquées, WebView2 préservé)"
}

function Invoke-EMUndoPolicies {
    param([switch]$Fallback)
    $n = Restore-EMRegistry -ForModules @('Policies')
    if ($Fallback) {
        foreach ($d in @(Get-EMPolicyDefinitions)) {
            $v = Get-EMRegValue -Key $d.Key -Name $d.Name
            if ($null -ne $v -and "$v" -eq "$($d.Value)") {
                if (Remove-EMRegValue -Key $d.Key -Name $d.Name) { $n++ }
            }
        }
        foreach ($k in @($Script:EdgePolicyKey, $Script:EdgeUpdatePolicyKey)) { [void](Remove-EMKeyIfEmpty -Key $k) }
    }
    return "$n stratégie(s) retirée(s) ou rétablie(s)"
}

# ═══════════════════════════════════════════════════════════════════════════
#   MODULE 2 : BLOCAGE DE L'EXÉCUTION (IFEO)
# ═══════════════════════════════════════════════════════════════════════════

function Get-EMIfeoKeys {
    $keys = @("$Script:IfeoKey\msedge.exe")
    if ($Script:Is64BitOS) { $keys += "$Script:IfeoKey32\msedge.exe" }
    return $keys
}

function Get-EMDebuggerKind {
    param([string]$Value)
    if (-not $Value) { return 'None' }
    if ($Value -match '--edge-redirect') { return 'Redirect' }
    if ($Value -match 'systray\.exe') { return 'Silent' }
    if ($Value -match 'cmd\.exe"?\s+/c\s+exit') { return 'LegacyV2' }
    return 'Foreign'
}

function Get-EMDebuggerPath {
    param([string]$Value)
    if (-not $Value) { return '' }
    if ($Value -match '^\s*"([^"]+)"') { return $Matches[1] }
    return ($Value.Trim() -split '\s+')[0]
}

function Install-EMRedirector {
    param([string]$Source)
    if (-not (Test-Path -LiteralPath $Source)) { throw "Fichier introuvable : $Source" }
    $source = (Resolve-Path -LiteralPath $Source).ProviderPath
    $dest = Join-Path $Script:RedirectorDir 'EdgeManager.exe'
    if (-not (Test-Path -LiteralPath $Script:RedirectorDir)) {
        [void](New-Item -ItemType Directory -Path $Script:RedirectorDir -Force)
    }
    if ($source -ne $dest) {
        $same = $false
        if (Test-Path -LiteralPath $dest) {
            $same = (Get-FileHash -LiteralPath $dest -Algorithm SHA256).Hash -eq
                (Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash
        }
        if (-not $same) {
            try {
                Copy-Item -LiteralPath $source -Destination $dest -Force
            } catch {
                if (Test-Path -LiteralPath $dest) {
                    Write-EMLog "Redirecteur en cours d'utilisation : la version installée est conservée." WARN
                } else {
                    throw
                }
            }
        }
    }
    # Retire la marque « fichier téléchargé » héritée de la copie
    try { Unblock-File -LiteralPath $dest } catch { }
    return $dest
}

function Uninstall-EMRedirector {
    $exe = Join-Path $Script:RedirectorDir 'EdgeManager.exe'
    if (Test-Path -LiteralPath $exe) {
        try {
            Remove-Item -LiteralPath $exe -Force
        } catch {
            Write-EMLog "Le redirecteur est en cours d'utilisation et n'a pas pu être supprimé : $exe" WARN
            return
        }
    }
    if ((Test-Path -LiteralPath $Script:RedirectorDir) -and -not (Get-ChildItem -LiteralPath $Script:RedirectorDir -Force)) {
        Remove-Item -LiteralPath $Script:RedirectorDir -Force
    }
}

function Invoke-EMApplyBlock {
    $debugger = ''
    $mode = ''
    if ($RedirectorSource) {
        try {
            $exe = Install-EMRedirector -Source $RedirectorSource
            $debugger = "`"$exe`" --edge-redirect"
            $mode = 'liens redirigés vers le navigateur par défaut'
            $Script:State.Redirector = @{ Path = $exe }
            Set-EMMarkerValue -Name 'SearchEngine' -Value $SearchEngine
        } catch {
            Write-EMLog "Redirection indisponible ($($_.Exception.Message)) : blocage silencieux utilisé." WARN
        }
    }
    if (-not $debugger) {
        $blocker = $Script:SilentBlocker
        if (-not (Test-Path -LiteralPath $blocker)) { throw "Composant Windows introuvable : $blocker" }
        $debugger = "`"$blocker`""
        $mode = 'blocage silencieux'
        if ($Script:State.Redirector) {
            Uninstall-EMRedirector
            $Script:State.Redirector = $null
        }
    }

    foreach ($key in Get-EMIfeoKeys) {
        $current = Get-EMRegValue -Key $key -Name 'Debugger'
        $kind = Get-EMDebuggerKind $current
        if ($kind -in @('Silent', 'Redirect', 'LegacyV2') -and
            -not (Find-EMRegEntry -Hive 'HKLM' -Key $key -Name 'Debugger')) {
            # Résidu d'une exécution précédente sans état mémorisé : on ne le considère pas comme valeur d'origine
            [void](Remove-EMRegValue -Key $key -Name 'Debugger')
        } elseif ($kind -eq 'Foreign' -and -not (Find-EMRegEntry -Hive 'HKLM' -Key $key -Name 'Debugger')) {
            Write-EMLog "Un autre outil avait défini un débogueur pour msedge.exe : il sera rétabli à la restauration." WARN
        }
        Set-EMTrackedValue -Module 'Block' -Key $key -Name 'Debugger' -Value $debugger -Kind 'String'
    }

    $stopped = Stop-EMEdgeProcesses
    $msg = "msedge.exe ne peut plus démarrer ($mode)"
    if ($stopped -gt 0) { $msg += " - $stopped processus Edge fermé(s)" }
    return $msg
}

function Invoke-EMUndoBlock {
    $n = Restore-EMRegistry -ForModules @('Block')
    foreach ($key in Get-EMIfeoKeys) {
        $kind = Get-EMDebuggerKind (Get-EMRegValue -Key $key -Name 'Debugger')
        if ($kind -in @('Silent', 'Redirect')) {
            [void](Remove-EMRegValue -Key $key -Name 'Debugger')
            [void](Remove-EMKeyIfEmpty -Key $key)
            $n++
        }
    }
    if ($Script:State.Redirector -or (Test-Path -LiteralPath (Join-Path $Script:RedirectorDir 'EdgeManager.exe'))) {
        Uninstall-EMRedirector
        $Script:State.Redirector = $null
    }
    return 'msedge.exe peut de nouveau démarrer'
}

# ═══════════════════════════════════════════════════════════════════════════
#   MODULE 3 : RACCOURCIS
# ═══════════════════════════════════════════════════════════════════════════

function Get-EMShortcutDirs {
    $dirs = @(
        (Join-Path $env:PUBLIC 'Desktop'),
        (Join-Path $env:ProgramData 'Microsoft\Windows\Start Menu\Programs'),
        [Environment]::GetFolderPath('Desktop'),
        (Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs')
    )
    return @($dirs | Where-Object { $_ -and (Test-Path -LiteralPath $_) } | Select-Object -Unique)
}

function Get-EMEdgeShortcuts {
    $found = @()
    $shell = $null
    try { $shell = New-Object -ComObject WScript.Shell } catch { return $found }
    foreach ($dir in Get-EMShortcutDirs) {
        foreach ($f in @(Get-ChildItem -LiteralPath $dir -Filter 'Microsoft Edge*.lnk' -File -ErrorAction SilentlyContinue)) {
            $target = ''
            try { $target = $shell.CreateShortcut($f.FullName).TargetPath } catch { }
            if ($target -match '\\msedge\.exe$') { $found += $f.FullName }
        }
    }
    return $found
}

function Test-EMShortcutEntry {
    param($Entry)
    if (-not $Entry.Original -or -not $Entry.Backup) { return $false }
    if (-not $Entry.Original.EndsWith('.lnk', [StringComparison]::OrdinalIgnoreCase)) { return $false }
    if (-not $Entry.Backup.StartsWith($Script:BackupRoot + '\', [StringComparison]::OrdinalIgnoreCase)) { return $false }
    # Seuls les dossiers de raccourcis connus sont acceptés : l'état relu du registre pourrait avoir été altéré
    $parent = Split-Path -Path $Entry.Original -Parent
    foreach ($d in @(
            (Join-Path $env:PUBLIC 'Desktop'),
            (Join-Path $env:ProgramData 'Microsoft\Windows\Start Menu\Programs'),
            [Environment]::GetFolderPath('Desktop'),
            (Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'))) {
        if ($d -and $parent -eq $d) { return $true }
    }
    return $false
}

function Invoke-EMApplyShortcuts {
    $dir = Join-Path $Script:BackupRoot 'Shortcuts'
    if (-not (Test-Path -LiteralPath $dir)) { [void](New-Item -ItemType Directory -Path $dir -Force) }
    $moved = 0
    foreach ($path in @(Get-EMEdgeShortcuts)) {
        # Préfixe aléatoire : deux raccourcis de même nom (Bureau public et personnel) ne s'écrasent pas
        $dest = Join-Path $dir ('{0}_{1}' -f ([guid]::NewGuid().ToString('N').Substring(0, 8)),
            (Split-Path -Path $path -Leaf))
        Move-Item -LiteralPath $path -Destination $dest -Force
        [void]$Script:State.Shortcuts.Add(@{ Original = $path; Backup = $dest })
        $moved++
    }
    if ($moved -eq 0) { return 'Aucun raccourci Edge présent' }
    return "$moved raccourci(s) retiré(s) et sauvegardé(s)"
}

function Invoke-EMUndoShortcuts {
    $restored = 0
    foreach ($s in @($Script:State.Shortcuts)) {
        if (Test-EMShortcutEntry $s) {
            if ((Test-Path -LiteralPath $s.Backup) -and -not (Test-Path -LiteralPath $s.Original) -and
                (Test-Path -LiteralPath (Split-Path -Path $s.Original -Parent))) {
                Move-Item -LiteralPath $s.Backup -Destination $s.Original
                $restored++
            } elseif (Test-Path -LiteralPath $s.Backup) {
                Remove-Item -LiteralPath $s.Backup -Force
            }
        }
        $Script:State.Shortcuts.Remove($s)
    }
    return "$restored raccourci(s) remis en place"
}

# ═══════════════════════════════════════════════════════════════════════════
#   MODULE 4 : TÂCHES PLANIFIÉES (API COM du Planificateur, sans dépendance de module)
# ═══════════════════════════════════════════════════════════════════════════

function Get-EMEdgeTasks {
    $result = @()
    try {
        $svc = New-Object -ComObject 'Schedule.Service'
        $svc.Connect()
        $queue = New-Object System.Collections.Queue
        $queue.Enqueue($svc.GetFolder('\'))
        while ($queue.Count -gt 0) {
            $folder = $queue.Dequeue()
            try {
                foreach ($t in $folder.GetTasks(1)) {
                    foreach ($p in $Script:TaskPatterns) {
                        if ($t.Name -like $p) {
                            $result += $t
                            break
                        }
                    }
                }
            } catch { }
            try {
                foreach ($sub in $folder.GetFolders(0)) {
                    if ($sub.Path -notlike '\Microsoft\Windows*') { $queue.Enqueue($sub) }
                }
            } catch { }
        }
    } catch {
        Write-EMLog "Planificateur de tâches inaccessible : $($_.Exception.Message)" DEBUG
    }
    return $result
}

function Invoke-EMApplyTasks {
    $tasks = @(Get-EMEdgeTasks)
    if ($tasks.Count -eq 0) { return 'Aucune tâche Edge présente' }
    $n = 0
    foreach ($t in $tasks) {
        $known = $false
        foreach ($e in $Script:State.Tasks) {
            if ($e.Path -eq $t.Path) {
                $known = $true
                break
            }
        }
        if (-not $known) { [void]$Script:State.Tasks.Add(@{ Path = $t.Path; Enabled = [bool]$t.Enabled }) }
        if ($t.Enabled) {
            $t.Enabled = $false
            $n++
        }
    }
    return "$n tâche(s) désactivée(s) sur $($tasks.Count)"
}

function Invoke-EMUndoTasks {
    param([switch]$Fallback)
    $entries = @($Script:State.Tasks)
    $n = 0
    foreach ($t in @(Get-EMEdgeTasks)) {
        $want = $null
        foreach ($e in $entries) {
            if ($e.Path -eq $t.Path) {
                $want = [bool]$e.Enabled
                break
            }
        }
        # Restauration de secours (aucun état mémorisé) : les tâches sont simplement réactivées
        if ($null -eq $want -and $Fallback -and $entries.Count -eq 0) { $want = $true }
        if ($null -ne $want -and [bool]$t.Enabled -ne $want) {
            $t.Enabled = $want
            $n++
        }
    }
    $Script:State.Tasks.Clear()
    return "$n tâche(s) rétablie(s)"
}

# ═══════════════════════════════════════════════════════════════════════════
#   MODULE 5 : SERVICES
# ═══════════════════════════════════════════════════════════════════════════

function Get-EMServiceStartMode {
    param([string]$Name)
    $key = "SYSTEM\CurrentControlSet\Services\$Name"
    $start = Get-EMRegValue -Key $key -Name 'Start'
    if ($null -eq $start) { return $null }
    $delayed = Get-EMRegValue -Key $key -Name 'DelayedAutostart'
    switch ([int]$start) {
        2       { if ($delayed -eq 1) { return 'delayed-auto' } else { return 'auto' } }
        3       { return 'demand' }
        4       { return 'disabled' }
        0       { return 'boot' }
        1       { return 'system' }
        default { return 'demand' }
    }
}

function Set-EMServiceStartMode {
    param([string]$Name, [string]$Mode)
    if ($Mode -notin @('auto', 'delayed-auto', 'demand', 'disabled')) {
        throw "Mode de démarrage non pris en charge : $Mode"
    }
    $r = Invoke-EMNative 'sc.exe' @('config', $Name, 'start=', $Mode)
    if ($r.ExitCode -eq 0) { return }
    # Repli : écriture directe de la configuration (services dont le gestionnaire refuse la modification)
    $start = @{ 'auto' = 2; 'delayed-auto' = 2; 'demand' = 3; 'disabled' = 4 }[$Mode]
    $base = Open-EMBaseKey 'HKLM'
    try {
        $k = $base.OpenSubKey("SYSTEM\CurrentControlSet\Services\$Name", $true)
        if (-not $k) { throw "sc.exe config $Name a échoué ($($r.ExitCode)) : $($r.Output)" }
        try {
            $k.SetValue('Start', $start, [Microsoft.Win32.RegistryValueKind]::DWord)
            if ($Mode -eq 'delayed-auto') {
                $k.SetValue('DelayedAutostart', 1, [Microsoft.Win32.RegistryValueKind]::DWord)
            } elseif ($Mode -eq 'auto') {
                $k.SetValue('DelayedAutostart', 0, [Microsoft.Win32.RegistryValueKind]::DWord)
            }
        } finally {
            $k.Close()
        }
    } catch {
        throw "Impossible de modifier le démarrage du service $Name : $($r.Output) / $($_.Exception.Message)"
    } finally {
        $base.Close()
    }
}

function Restore-EMServiceDelayed {
    param([string]$Name, [string]$Raw)
    try {
        $key = "SYSTEM\CurrentControlSet\Services\$Name"
        $current = Get-EMRegValue -Key $key -Name 'DelayedAutostart'
        if ($Raw -eq '') {
            if ($null -ne $current) { [void](Remove-EMRegValue -Key $key -Name 'DelayedAutostart') }
            return
        }
        if ($null -ne $current -and [int]$current -eq [int]$Raw) { return }
        $base = Open-EMBaseKey 'HKLM'
        try {
            $k = $base.OpenSubKey($key, $true)
            if ($k) {
                try {
                    $k.SetValue('DelayedAutostart', [int]$Raw, [Microsoft.Win32.RegistryValueKind]::DWord)
                } finally {
                    $k.Close()
                }
            }
        } finally {
            $base.Close()
        }
    } catch {
        Write-EMLog "Service $Name : indicateur de démarrage différé non rétabli ($($_.Exception.Message))" DEBUG
    }
}

function Invoke-EMApplyServices {
    $found = 0
    $n = 0
    foreach ($name in $Script:EdgeServices) {
        $mode = Get-EMServiceStartMode $name
        if ($null -eq $mode) { continue }
        $found++
        $known = $false
        foreach ($e in $Script:State.Services) {
            if ($e.Name -eq $name) {
                $known = $true
                break
            }
        }
        if (-not $known) {
            # La valeur brute DelayedAutostart est mémorisée : sc.exe la remet à zéro à chaque changement
            $delayed = Get-EMRegValue -Key "SYSTEM\CurrentControlSet\Services\$name" -Name 'DelayedAutostart'
            [void]$Script:State.Services.Add(@{
                Name      = $name
                StartMode = $mode
                Delayed   = $(if ($null -eq $delayed) { '' } else { [string][int]$delayed })
            })
        }
        $svc = Get-Service -Name $name -ErrorAction SilentlyContinue
        if ($svc -and $svc.Status -ne 'Stopped') {
            try {
                $svc.Stop()
                $svc.WaitForStatus('Stopped', [TimeSpan]::FromSeconds(15))
            } catch {
                Write-EMLog "Arrêt du service $name : $($_.Exception.Message)" WARN
            }
        }
        if ($mode -ne 'disabled') {
            Set-EMServiceStartMode $name 'disabled'
            $n++
        }
    }
    if ($found -eq 0) { return 'Aucun service Edge présent' }
    return "$n service(s) désactivé(s) sur $found"
}

function Invoke-EMUndoServices {
    param([switch]$Fallback)
    $n = 0
    foreach ($name in $Script:EdgeServices) {
        $current = Get-EMServiceStartMode $name
        if ($null -eq $current) { continue }
        $want = $null
        $entry = $null
        foreach ($e in $Script:State.Services) {
            if ($e.Name -eq $name) {
                $want = $e.StartMode
                $entry = $e
                break
            }
        }
        if (-not $want -and $Fallback -and $current -eq 'disabled') { $want = $Script:ServiceDefaults[$name] }
        if ($want -and $want -ne $current -and $want -in @('auto', 'delayed-auto', 'demand', 'disabled')) {
            Set-EMServiceStartMode $name $want
            $n++
        }
        if ($entry -and $null -ne $entry.Delayed) { Restore-EMServiceDelayed -Name $name -Raw ([string]$entry.Delayed) }
    }
    $Script:State.Services.Clear()
    return "$n service(s) rétabli(s)"
}

# ═══════════════════════════════════════════════════════════════════════════
#   MODULE 6 : FICHIER HOSTS
# ═══════════════════════════════════════════════════════════════════════════

function Read-EMHosts {
    $bytes = [IO.File]::ReadAllBytes($Script:HostsFile)
    $bom = ($bytes.Length -ge 3 -and $bytes[0] -eq 0xEF -and $bytes[1] -eq 0xBB -and $bytes[2] -eq 0xBF)
    $encoding = if ($bom) { New-Object System.Text.UTF8Encoding($true) } else { [Text.Encoding]::Default }
    $text = $encoding.GetString($bytes)
    if ($text.Length -gt 0 -and $text[0] -eq [char]0xFEFF) { $text = $text.Substring(1) }
    return @{ Lines = [string[]]($text -split "\r?\n"); Encoding = $encoding }
}

function Test-EMHostsBlock {
    param([string[]]$Lines, [switch]$V2)
    foreach ($l in $Lines) {
        $t = $l.Trim()
        if ($V2) {
            if ($t -eq $Script:HostsV2Begin) { return $true }
        } elseif ($t -like '# >>> EdgeManager BEGIN*') {
            return $true
        }
    }
    return $false
}

# Retire les blocs Edge Manager. Seules les entrées connues sont supprimées : une modification
# manuelle à l'intérieur du bloc, ou un marqueur de fin manquant, ne fait rien perdre.
function Remove-EMHostsBlock {
    param([string[]]$Lines, [switch]$V2Only)
    $known = @($Script:HostsDomains + $Script:HostsDomainsV2)
    $out = New-Object System.Collections.Generic.List[string]
    $inBlock = $false
    foreach ($l in $Lines) {
        $t = $l.Trim()
        $isV2Begin = ($t -eq $Script:HostsV2Begin)
        $isV2End   = ($t -eq $Script:HostsV2End)
        $isV3Begin = ($t -like '# >>> EdgeManager BEGIN*')
        $isV3End   = ($t -like '# <<< EdgeManager END*')
        if ($isV2Begin -or (-not $V2Only -and $isV3Begin)) {
            $inBlock = $true
            continue
        }
        if ($isV2End -or (-not $V2Only -and $isV3End)) {
            $inBlock = $false
            continue
        }
        if ($inBlock -and $t -match '^(0\.0\.0\.0|127\.0\.0\.1)\s+(\S+)' -and $known -contains $Matches[2]) { continue }
        $out.Add($l)
    }
    while ($out.Count -gt 0 -and [string]::IsNullOrWhiteSpace($out[$out.Count - 1])) { $out.RemoveAt($out.Count - 1) }
    return , $out.ToArray()
}

function Write-EMHosts {
    param([string[]]$Lines, $Encoding)
    $text = ($Lines -join "`r`n") + "`r`n"
    $item = Get-Item -LiteralPath $Script:HostsFile -Force
    $readOnly = $item.IsReadOnly
    if ($readOnly) { $item.IsReadOnly = $false }
    try {
        for ($i = 1; $i -le 5; $i++) {
            # Le fichier peut être verrouillé un court instant (antivirus, client DNS) : jusqu'à 5 tentatives
            try {
                [IO.File]::WriteAllText($Script:HostsFile, $text, $Encoding)
                break
            } catch [System.IO.IOException] {
                if ($i -eq 5) { throw }
                Start-Sleep -Milliseconds 300
            }
        }
    } finally {
        if ($readOnly) { (Get-Item -LiteralPath $Script:HostsFile -Force).IsReadOnly = $true }
    }
    [void](Invoke-EMNative 'ipconfig.exe' @('/flushdns'))
}

function Invoke-EMApplyHosts {
    $h = Read-EMHosts
    if (-not $Script:State.Hosts) {
        $dir = Join-Path $Script:BackupRoot 'Hosts'
        if (-not (Test-Path -LiteralPath $dir)) { [void](New-Item -ItemType Directory -Path $dir -Force) }
        $backup = Join-Path $dir ('hosts_{0}.bak' -f (Get-Date -Format 'yyyyMMdd_HHmmss'))
        Copy-Item -LiteralPath $Script:HostsFile -Destination $backup -Force
        $Script:State.Hosts = @{ Applied = $true; Backup = $backup }
    }
    $lines = New-Object System.Collections.Generic.List[string]
    foreach ($l in (Remove-EMHostsBlock -Lines $h.Lines)) { $lines.Add($l) }
    $lines.Add('')
    $lines.Add($Script:HostsBegin)
    foreach ($d in $Script:HostsDomains) { $lines.Add("0.0.0.0 $d") }
    $lines.Add($Script:HostsEnd)
    Write-EMHosts -Lines $lines.ToArray() -Encoding $h.Encoding
    return "$($Script:HostsDomains.Count) domaines bloqués (cache DNS vidé)"
}

function Invoke-EMUndoHosts {
    $h = Read-EMHosts
    if (Test-EMHostsBlock -Lines $h.Lines) {
        $clean = Remove-EMHostsBlock -Lines $h.Lines
        $backup = if ($Script:State.Hosts) { $Script:State.Hosts.Backup } else { '' }
        $exact = $false
        if ($backup -and $backup.StartsWith($Script:BackupRoot + '\', [StringComparison]::OrdinalIgnoreCase) -and
            (Test-Path -LiteralPath $backup)) {
            # Si le fichier n'a pas été modifié par ailleurs, on remet la copie d'origine à l'octet près
            $saved = $Script:HostsFile
            try {
                $Script:HostsFile = $backup
                $b = Read-EMHosts
            } finally {
                $Script:HostsFile = $saved
            }
            if (-not (Test-EMHostsBlock -Lines $b.Lines) -and -not (Test-EMHostsBlock -Lines $b.Lines -V2) -and
                ((Remove-EMHostsBlock -Lines $b.Lines) -join "`n") -ceq ($clean -join "`n")) {
                $item = Get-Item -LiteralPath $Script:HostsFile -Force
                $readOnly = $item.IsReadOnly
                if ($readOnly) { $item.IsReadOnly = $false }
                try {
                    [IO.File]::WriteAllBytes($Script:HostsFile, [IO.File]::ReadAllBytes($backup))
                } finally {
                    if ($readOnly) { (Get-Item -LiteralPath $Script:HostsFile -Force).IsReadOnly = $true }
                }
                [void](Invoke-EMNative 'ipconfig.exe' @('/flushdns'))
                $exact = $true
            }
        }
        if (-not $exact) {
            Write-EMLog 'Hosts modifié depuis la sauvegarde : seul le bloc Edge Manager est retiré.' DEBUG
            Write-EMHosts -Lines $clean -Encoding $h.Encoding
        }
        $Script:State.Hosts = $null
        return $(if ($exact) { 'Fichier hosts d''origine rétabli à l''identique' } else { 'Bloc Edge Manager retiré du fichier hosts' })
    }
    $Script:State.Hosts = $null
    return 'Aucun bloc Edge Manager dans le fichier hosts'
}

# ═══════════════════════════════════════════════════════════════════════════
#   MIGRATION / RÉPARATION DE LA VERSION 2
# ═══════════════════════════════════════════════════════════════════════════

function Test-EMAppLockerRules {
    # Vrai si une collection AppLocker contient au moins une règle (autre que la fausse règle v2)
    $root = 'SOFTWARE\Policies\Microsoft\Windows\SrpV2'
    $info = Get-EMRegKeyInfo -Key $root
    if (-not $info) { return $false }
    foreach ($collection in $info.SubKeyNames) {
        $c = Get-EMRegKeyInfo -Key "$root\$collection"
        if ($c -and @($c.SubKeyNames | Where-Object { $_ -ne '{EdgeManager-Block-Rule}' }).Count -gt 0) { return $true }
    }
    return $false
}

function Get-EMLegacyItems {
    param($State)
    if (-not $State) { $State = New-EMState }
    $items = New-Object System.Collections.ArrayList
    $add = {
        param($Id, $Text, $Ambiguous)
        [void]$items.Add([pscustomobject]@{ Id = $Id; Description = $Text; Ambiguous = [bool]$Ambiguous })
    }

    $tracked = {
        param($Key, $Name)
        foreach ($e in $State.Registry) { if ($e.Key -eq $Key -and $e.Name -eq $Name) { return $true } }
        return $false
    }

    $markerVersion = [string](Get-EMRegValue -Hive $Script:MarkerHive -Key $Script:MarkerKey -Name 'Version')
    if ($markerVersion -like '2*') {
        & $add 'MarkerV2' 'Désactivation de la version 2.0 encore active' $false
    }

    $ifeo = 0
    foreach ($exe in $Script:V2IfeoExecutables) {
        foreach ($base in @($Script:IfeoKey, $Script:IfeoKey32)) {
            if ((Get-EMDebuggerKind (Get-EMRegValue -Key "$base\$exe" -Name 'Debugger')) -eq 'LegacyV2') { $ifeo++ }
        }
    }
    if ($ifeo -gt 0) { & $add 'IfeoV2' "Blocage v2 par cmd.exe ($ifeo entrée(s)) : fenêtre console furtive à chaque lancement" $false }

    try {
        if (Test-EMHostsBlock -Lines (Read-EMHosts).Lines -V2) {
            & $add 'HostsV2' 'Bloc hosts v2 (bloque assets.msn.com : Widgets et actualités Windows cassés)' $false
        }
    } catch { }

    $srp = 'SOFTWARE\Policies\Microsoft\Windows\SrpV2\Exe'
    if (Test-EMRegKey -Key "$srp\{EdgeManager-Block-Rule}") {
        & $add 'AppLockerRule' 'Fausse règle AppLocker v2 (XML invalide, sans effet)' $false
    }
    $srpInfo = Get-EMRegKeyInfo -Key $srp
    if ($srpInfo -and $srpInfo.ValueNames.Count -eq 0 -and
        @($srpInfo.SubKeyNames | Where-Object { $_ -ne '{EdgeManager-Block-Rule}' }).Count -eq 0) {
        & $add 'AppLockerEmpty' 'Collection AppLocker « Exe » vide laissée par la v2' $false
    }

    $asr = 'SOFTWARE\Policies\Microsoft\Windows Defender\Windows Defender Exploit Guard\ASR'
    if ($null -ne (Get-EMRegValue -Key $asr -Name 'ExploitGuard_ASR_Rules')) {
        $rules = Get-EMRegKeyInfo -Key "$asr\Rules"
        if (-not $rules -or $rules.ValueNames.Count -eq 0) {
            & $add 'AsrEmpty' 'Stratégie ASR activée sans aucune règle (réglage v2 sans effet)' $false
        }
    }

    foreach ($n in $Script:V2UpdateValueNames) {
        if ($null -ne (Get-EMRegValue -Key $Script:EdgeUpdatePolicyKey -Name $n) -and -not (& $tracked $Script:EdgeUpdatePolicyKey $n)) {
            & $add 'UpdateDefaultV2' "Stratégie $n : peut aussi bloquer WebView2 (programme de mise à jour commun avec Teams, Outlook, Widgets…)" $true
        }
    }
    if ($null -ne (Get-EMRegValue -Key 'SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate' -Name 'UpdateDefault')) {
        & $add 'Wow64UpdateDefault' 'Valeur UpdateDefault v2 placée hors des stratégies (sans effet)' $false
    }
    if ($null -ne (Get-EMRegValue -Key $Script:EdgePolicyKey -Name 'EdgePreloadEnabled') -and -not (& $tracked $Script:EdgePolicyKey 'EdgePreloadEnabled')) {
        & $add 'EdgePreload' 'Stratégie inexistante « EdgePreloadEnabled » écrite par la v2' $false
    }
    $legacyEdgeKey = 'SOFTWARE\Policies\Microsoft\MicrosoftEdge'
    if ($null -ne (Get-EMRegValue -Key $legacyEdgeKey -Name 'AllowPrelaunch') -or $null -ne (Get-EMRegValue -Key $legacyEdgeKey -Name 'AllowTabPreloading')) {
        & $add 'LegacyEdgeRoot' 'Stratégies Edge Legacy v2 mal placées (sans effet)' $false
    }

    $evidence = @($items | Where-Object { -not $_.Ambiguous }).Count -gt 0
    if ($evidence -and (Get-EMServiceStartMode 'AppIDSvc') -in @('auto', 'delayed-auto') -and -not (Test-EMAppLockerRules)) {
        & $add 'AppIdSvc' 'Service AppIDSvc forcé en démarrage automatique par la v2 (normalement : manuel)' $true
    }
    return $items.ToArray()
}

function Invoke-EMLegacyRepair {
    param([switch]$Explicit)
    $state = if ($Script:State) { $Script:State } else { Read-EMState }
    $items = @(Get-EMLegacyItems -State $state)
    if ($items.Count -eq 0) { return @() }
    $evidence = @($items | Where-Object { -not $_.Ambiguous }).Count -gt 0
    $ids = @($items | ForEach-Object { $_.Id })
    $done = New-Object System.Collections.ArrayList
    $isTracked = {
        param($Key, $Name)
        foreach ($e in $state.Registry) { if ($e.Key -eq $Key -and $e.Name -eq $Name) { return $true } }
        return $false
    }

    Write-EMLog 'Nettoyage des résidus de la version 2.0…' INFO

    # Chaque étape est isolée : un refus (ex. Protection contre les falsifications de Defender)
    # n'empêche pas les autres réparations ni l'action principale.
    $step = {
        param([string]$Text, [scriptblock]$Body)
        try {
            & $Body
            [void]$done.Add($Text)
            Write-EMLog $Text OK
        } catch {
            Write-EMLog "$Text : impossible ($($_.Exception.Message))" WARN
        }
    }

    if ($ids -contains 'IfeoV2') {
        & $step 'Blocage v2 (cmd.exe) retiré' {
            foreach ($exe in $Script:V2IfeoExecutables) {
                foreach ($base in @($Script:IfeoKey, $Script:IfeoKey32)) {
                    $key = "$base\$exe"
                    if ((Get-EMDebuggerKind (Get-EMRegValue -Key $key -Name 'Debugger')) -eq 'LegacyV2') {
                        [void](Remove-EMRegValue -Key $key -Name 'Debugger')
                        [void](Remove-EMKeyIfEmpty -Key $key)
                    }
                }
            }
        }
    }
    if ($ids -contains 'HostsV2') {
        & $step 'Bloc hosts v2 retiré (assets.msn.com de nouveau accessible)' {
            $h = Read-EMHosts
            Write-EMHosts -Lines (Remove-EMHostsBlock -Lines $h.Lines -V2Only) -Encoding $h.Encoding
        }
    }
    $srpRoot = 'SOFTWARE\Policies\Microsoft\Windows\SrpV2'
    if ($ids -contains 'AppLockerRule') {
        & $step 'Fausse règle AppLocker supprimée' {
            $base = Open-EMBaseKey 'HKLM'
            try {
                $base.DeleteSubKeyTree("$srpRoot\Exe\{EdgeManager-Block-Rule}", $false)
            } finally {
                $base.Close()
            }
        }
    }
    if ($ids -contains 'AppLockerRule' -or $ids -contains 'AppLockerEmpty') {
        & $step 'Collection AppLocker vide supprimée' {
            [void](Remove-EMKeyIfEmpty -Key "$srpRoot\Exe")
            [void](Remove-EMKeyIfEmpty -Key $srpRoot)
            if (Test-EMRegKey -Key "$srpRoot\Exe") { throw 'la clé est toujours présente' }
        }
    }
    if ($ids -contains 'AsrEmpty') {
        & $step 'Stratégie ASR vide retirée' {
            $asr = 'SOFTWARE\Policies\Microsoft\Windows Defender\Windows Defender Exploit Guard\ASR'
            [void](Remove-EMRegValue -Key $asr -Name 'ExploitGuard_ASR_Rules')
            [void](Remove-EMKeyIfEmpty -Key "$asr\Rules")
            [void](Remove-EMKeyIfEmpty -Key $asr)
            [void](Remove-EMKeyIfEmpty -Key 'SOFTWARE\Policies\Microsoft\Windows Defender\Windows Defender Exploit Guard')
        }
    }
    if ($ids -contains 'AppIdSvc' -and ($evidence -or $Explicit)) {
        & $step 'AppIDSvc remis en démarrage manuel (valeur Windows par défaut)' { Set-EMServiceStartMode 'AppIDSvc' 'demand' }
    }
    if ($ids -contains 'UpdateDefaultV2' -and ($evidence -or $Explicit)) {
        & $step 'Stratégies globales de la v2 retirées (UpdateDefault, InstallDefault, AutoUpdateCheckPeriodMinutes)' {
            foreach ($n in $Script:V2UpdateValueNames) {
                if (-not (& $isTracked $Script:EdgeUpdatePolicyKey $n)) { [void](Remove-EMRegValue -Key $Script:EdgeUpdatePolicyKey -Name $n) }
            }
            [void](Remove-EMKeyIfEmpty -Key $Script:EdgeUpdatePolicyKey)
        }
    }
    if ($ids -contains 'Wow64UpdateDefault') {
        & $step 'Valeur UpdateDefault hors stratégie retirée' {
            [void](Remove-EMRegValue -Key 'SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate' -Name 'UpdateDefault')
        }
    }
    if ($ids -contains 'EdgePreload') {
        & $step 'Stratégie inexistante EdgePreloadEnabled retirée' {
            [void](Remove-EMRegValue -Key $Script:EdgePolicyKey -Name 'EdgePreloadEnabled')
        }
    }
    if ($ids -contains 'LegacyEdgeRoot') {
        & $step 'Stratégies Edge Legacy mal placées retirées' {
            $k = 'SOFTWARE\Policies\Microsoft\MicrosoftEdge'
            [void](Remove-EMRegValue -Key $k -Name 'AllowPrelaunch')
            [void](Remove-EMRegValue -Key $k -Name 'AllowTabPreloading')
            [void](Remove-EMKeyIfEmpty -Key $k)
        }
    }
    if ($ids -contains 'MarkerV2') {
        # La v2 était encore active : on retire l'intégralité de ses réglages avant d'appliquer la v3
        & $step 'Réglages de la désactivation v2 retirés (stratégies, tâches, services, marqueur)' {
            foreach ($n in $Script:V2EdgePolicyNames) {
                if (-not (& $isTracked $Script:EdgePolicyKey $n)) { [void](Remove-EMRegValue -Key $Script:EdgePolicyKey -Name $n) }
            }
            foreach ($guid in $Script:EdgeChannels.Values) {
                if (-not (& $isTracked $Script:EdgeUpdatePolicyKey "Update$guid")) { [void](Remove-EMRegValue -Key $Script:EdgeUpdatePolicyKey -Name "Update$guid") }
            }
            foreach ($n in $Script:V2UpdateValueNames) {
                if (-not (& $isTracked $Script:EdgeUpdatePolicyKey $n)) { [void](Remove-EMRegValue -Key $Script:EdgeUpdatePolicyKey -Name $n) }
            }
            foreach ($k in @($Script:EdgePolicyKey, $Script:EdgeUpdatePolicyKey)) { [void](Remove-EMKeyIfEmpty -Key $k) }
            foreach ($t in @(Get-EMEdgeTasks)) { if (-not $t.Enabled) { $t.Enabled = $true } }
            foreach ($name in $Script:EdgeServices) {
                if ((Get-EMServiceStartMode $name) -eq 'disabled') {
                    try { Set-EMServiceStartMode $name $Script:ServiceDefaults[$name] } catch { Write-EMLog "$name : $($_.Exception.Message)" WARN }
                }
            }
            foreach ($n in @('DisabledDate', 'DisabledBy', 'Methods', 'Version')) { [void](Remove-EMRegValue -Hive $Script:MarkerHive -Key $Script:MarkerKey -Name $n) }
            [void](Remove-EMKeyIfEmpty -Hive $Script:MarkerHive -Key $Script:MarkerKey)
        }
    }

    return $done.ToArray()
}

# ═══════════════════════════════════════════════════════════════════════════
#   ÉTAT GLOBAL
# ═══════════════════════════════════════════════════════════════════════════

function New-EMModuleState {
    param([string]$Id, [string]$State, [string]$Detail)
    return [pscustomobject]@{ Id = $Id; Title = $Script:ModuleTitles[$Id]; State = $State; Detail = $Detail }
}

function Get-EMRatioState {
    param([int]$Ok, [int]$Total)
    if ($Total -eq 0) { return 'NotApplicable' }
    if ($Ok -eq $Total) { return 'Applied' }
    if ($Ok -gt 0) { return 'Partial' }
    return 'NotApplied'
}

function Get-EMModulesStatus {
    param($State)
    $out = @()

    $defs = @(Get-EMPolicyDefinitions)
    $ok = 0
    foreach ($d in $defs) {
        $v = Get-EMRegValue -Key $d.Key -Name $d.Name
        if ($null -ne $v -and "$v" -eq "$($d.Value)") { $ok++ }
    }
    $out += New-EMModuleState 'Policies' (Get-EMRatioState $ok $defs.Count) "$ok / $($defs.Count) stratégies en place"

    $values = @(Get-EMIfeoKeys | ForEach-Object { [string](Get-EMRegValue -Key $_ -Name 'Debugger') })
    $kinds = @($values | ForEach-Object { Get-EMDebuggerKind $_ })
    $okCount = @($kinds | Where-Object { $_ -in @('Silent', 'Redirect') }).Count
    $mode = $kinds[0]
    $blockState = Get-EMRatioState $okCount $kinds.Count
    $detail = switch ($mode) {
        'Redirect' { 'Liens redirigés vers le navigateur par défaut' }
        'Silent'   { 'Blocage silencieux' }
        'LegacyV2' { 'Blocage hérité de la v2 (à migrer)' }
        'Foreign'  { 'Débogueur défini par un autre outil' }
        default    { 'msedge.exe peut être lancé' }
    }
    if ($mode -eq 'Redirect') {
        $exe = Get-EMDebuggerPath $values[0]
        if (-not $exe -or -not (Test-Path -LiteralPath $exe)) {
            $blockState = 'Partial'
            $mode = 'Broken'
            $detail = 'Redirecteur introuvable : réappliquez ce module'
        }
    }
    if ($mode -in @('LegacyV2', 'Foreign')) { $blockState = 'Partial' }
    $blockModule = New-EMModuleState 'Block' $blockState $detail
    $blockModule | Add-Member -NotePropertyName Mode -NotePropertyValue $mode
    $out += $blockModule

    $present = @(Get-EMEdgeShortcuts).Count
    $moved = @($State.Shortcuts | Where-Object { $_.Backup -and (Test-Path -LiteralPath $_.Backup) }).Count
    $scState = if ($present -eq 0 -and $moved -gt 0) {
        'Applied'
    } elseif ($present -gt 0 -and $moved -gt 0) {
        'Partial'
    } elseif ($present -gt 0) {
        'NotApplied'
    } else {
        'NotApplicable'
    }
    $scDetail = if ($present -gt 0) {
        "$present raccourci(s) Edge présent(s)"
    } elseif ($moved -gt 0) {
        "$moved raccourci(s) sauvegardé(s)"
    } else {
        'Aucun raccourci Edge'
    }
    $out += New-EMModuleState 'Shortcuts' $scState $scDetail

    $tasks = @(Get-EMEdgeTasks)
    $disabled = @($tasks | Where-Object { -not $_.Enabled }).Count
    $tDetail = if ($tasks.Count -eq 0) { 'Aucune tâche Edge' } else { "$disabled / $($tasks.Count) tâche(s) désactivée(s)" }
    $out += New-EMModuleState 'Tasks' (Get-EMRatioState $disabled $tasks.Count) $tDetail

    $svcModes = @($Script:EdgeServices | ForEach-Object { Get-EMServiceStartMode $_ } | Where-Object { $_ })
    $svcOff = @($svcModes | Where-Object { $_ -eq 'disabled' }).Count
    $sDetail = if ($svcModes.Count -eq 0) { 'Aucun service Edge' } else { "$svcOff / $($svcModes.Count) service(s) désactivé(s)" }
    $out += New-EMModuleState 'Services' (Get-EMRatioState $svcOff $svcModes.Count) $sDetail

    $hostsOn = $false
    try { $hostsOn = Test-EMHostsBlock -Lines (Read-EMHosts).Lines } catch { }
    $out += New-EMModuleState 'Hosts' $(if ($hostsOn) { 'Applied' } else { 'NotApplied' }) $(if ($hostsOn) { "$($Script:HostsDomains.Count) domaines bloqués" } else { 'Fichier hosts standard' })

    return $out
}

function Get-EMStatus {
    $state = Read-EMState
    $modules = @(Get-EMModulesStatus -State $state)
    $byId = @{}
    foreach ($m in $modules) { $byId[$m.Id] = $m }
    $overall = if ($byId['Block'].State -eq 'Applied' -and $byId['Policies'].State -eq 'Applied') { 'Protected' }
               elseif (@($modules | Where-Object { $_.State -in @('Applied', 'Partial') }).Count -gt 0) { 'Partial' }
               else { 'Unprotected' }
    $edge = Get-EMEdgeInstall
    return [pscustomobject]@{
        EngineVersion  = $Script:EngineVersion
        ComputerName   = $env:COMPUTERNAME
        UserName       = "$env:USERDOMAIN\$env:USERNAME"
        IsAdmin        = (Test-EMAdmin)
        OsName         = (Get-EMOsName)
        Edge           = $edge
        WebView2       = (Get-EMWebView2)
        DefaultBrowser = (Get-EMDefaultBrowser)
        EdgeProcesses  = (Get-EMEdgeProcesses).Count
        Overall        = $overall
        BlockMode      = $byId['Block'].Mode
        Modules        = $modules
        AppliedModules = @($state.Modules)
        LastApplied    = [string](Get-EMRegValue -Hive $Script:MarkerHive -Key $Script:MarkerKey -Name 'AppliedAt')
        SearchEngine   = [string](Get-EMRegValue -Hive $Script:MarkerHive -Key $Script:MarkerKey -Name 'SearchEngine')
        Legacy         = @(Get-EMLegacyItems -State $state)
        LogFile        = $Script:LogFile
        BackupDir      = $Script:BackupRoot
    }
}

# ═══════════════════════════════════════════════════════════════════════════
#   ACTIONS
# ═══════════════════════════════════════════════════════════════════════════

function New-EMResult {
    param([string]$Module, [string]$Status, [string]$Message)
    return [pscustomobject]@{ Module = $Module; Title = $Script:ModuleTitles[$Module]; Status = $Status; Message = $Message }
}

function New-EMActionResult {
    param([string]$ActionName, $Results)
    $all = @($Results)
    $errors = @($all | Where-Object { $_.Status -eq 'ERROR' }).Count
    $code = if ($errors -eq 0) { 0 } elseif ($errors -lt @($all | Where-Object { $_.Module -ne 'Legacy' }).Count) { 2 } else { 1 }
    return [pscustomobject]@{ Action = $ActionName; Success = ($errors -eq 0); Errors = $errors; ExitCode = $code; Results = $all }
}

function Resolve-EMModules {
    if ($Modules) {
        $requested = @($Modules | ForEach-Object { $_ -split '[,;\s]+' } | Where-Object { $_ })
        $valid = @()
        foreach ($m in $requested) {
            $match = $Script:AllModules | Where-Object { $_ -eq $m } | Select-Object -First 1
            if (-not $match) { throw "Module inconnu : « $m ». Modules disponibles : $($Script:AllModules -join ', ')" }
            $valid += $match
        }
        return @($Script:AllModules | Where-Object { $valid -contains $_ })
    }
    if ($Methods) {
        switch ($Methods) {
            'All'      { return $Script:Presets.Strict }
            'Registry' { return @('Policies') }
            'Tasks'    { return @('Tasks', 'Services') }
            'Service'  { return @('Tasks', 'Services') }
            'Advanced' { return @('Block', 'Hosts') }
        }
    }
    return $Script:Presets[$Preset]
}

function New-EMRestorePoint {
    Write-EMLog "Création d'un point de restauration système…" INFO
    try {
        $warnings = $null
        Checkpoint-Computer -Description 'Edge Manager - avant modification' -RestorePointType 'MODIFY_SETTINGS' -WarningVariable warnings -WarningAction SilentlyContinue
        if ($warnings) { Write-EMLog 'Windows autorise un seul point de restauration par 24 h : le plus récent sera utilisé.' WARN }
        else { Write-EMLog 'Point de restauration créé.' OK }
    } catch {
        Write-EMLog "Point de restauration impossible (protection système désactivée ?) : $($_.Exception.Message)" WARN
    }
}

function Invoke-EMDisable {
    param([string[]]$Selected)
    $results = New-Object System.Collections.ArrayList
    $titles = @($Selected | ForEach-Object { $Script:ModuleTitles[$_] }) -join ', '
    Write-EMLog "Désactivation de Microsoft Edge - modules : $titles" STEP
    Initialize-EMDataRoot
    Set-EMProgress 3 'Préparation…'

    $Script:State = Read-EMState
    $legacy = @(Invoke-EMLegacyRepair)
    if ($legacy.Count -gt 0) { [void]$results.Add((New-EMResult 'Legacy' 'OK' "$($legacy.Count) résidu(s) de la v2 nettoyé(s)")) }

    if ($RestorePoint) {
        Set-EMProgress 6 'Point de restauration…'
        New-EMRestorePoint
    }

    $i = 0
    foreach ($m in $Selected) {
        $title = $Script:ModuleTitles[$m]
        Set-EMProgress ([int](10 + 85 * $i / $Selected.Count)) $title
        $i++
        try {
            $msg = switch ($m) {
                'Policies'  { Invoke-EMApplyPolicies }
                'Block'     { Invoke-EMApplyBlock }
                'Shortcuts' { Invoke-EMApplyShortcuts }
                'Tasks'     { Invoke-EMApplyTasks }
                'Services'  { Invoke-EMApplyServices }
                'Hosts'     { Invoke-EMApplyHosts }
            }
            if (-not $Script:State.Modules.Contains($m)) { [void]$Script:State.Modules.Add($m) }
            Write-EMLog "$title : $msg" OK
            [void]$results.Add((New-EMResult $m 'OK' "$msg"))
        } catch {
            Write-EMLog "$title : $($_.Exception.Message)" ERROR
            [void]$results.Add((New-EMResult $m 'ERROR' $_.Exception.Message))
        }
        Save-EMState
    }

    Set-EMMarkerValue -Name 'Version' -Value $Script:EngineVersion
    Set-EMMarkerValue -Name 'AppliedAt' -Value (Get-Date -Format 'yyyy-MM-dd HH:mm:ss')
    Set-EMMarkerValue -Name 'AppliedBy' -Value "$env:USERDOMAIN\$env:USERNAME"
    Set-EMMarkerValue -Name 'Modules' -Value (@($Script:State.Modules) -join ',')
    Set-EMProgress 100 'Terminé'
    return New-EMActionResult 'Disable' $results
}

function Test-EMModuleArtifacts {
    param([string]$Module)
    switch ($Module) {
        'Policies' {
            foreach ($d in @(Get-EMPolicyDefinitions)) {
                $v = Get-EMRegValue -Key $d.Key -Name $d.Name
                if ($null -ne $v -and "$v" -eq "$($d.Value)") { return $true }
            }
            return $false
        }
        'Block' {
            foreach ($k in Get-EMIfeoKeys) {
                if ((Get-EMDebuggerKind (Get-EMRegValue -Key $k -Name 'Debugger')) -in @('Silent', 'Redirect')) { return $true }
            }
            return (Test-Path -LiteralPath (Join-Path $Script:RedirectorDir 'EdgeManager.exe'))
        }
        'Hosts' { try { return (Test-EMHostsBlock -Lines (Read-EMHosts).Lines) } catch { return $false } }
        default { return $false }
    }
}

function Invoke-EMEnable {
    param([string[]]$Selected, [bool]$Full)
    $results = New-Object System.Collections.ArrayList
    Write-EMLog $(if ($Full) { 'Restauration complète de Microsoft Edge' } else { "Restauration : $(@($Selected | ForEach-Object { $Script:ModuleTitles[$_] }) -join ', ')" }) STEP
    Initialize-EMDataRoot
    $Script:State = Read-EMState
    $order = @('Hosts', 'Services', 'Tasks', 'Shortcuts', 'Block', 'Policies') | Where-Object { $Selected -contains $_ }

    $i = 0
    foreach ($m in $order) {
        $title = $Script:ModuleTitles[$m]
        Set-EMProgress ([int](5 + 80 * $i / [Math]::Max(1, @($order).Count))) $title
        $i++
        $wasApplied = $Script:State.Modules.Contains($m)
        if ($Full -and -not $wasApplied -and -not (Test-EMModuleArtifacts $m)) { continue }
        $fallback = -not $wasApplied
        try {
            $msg = switch ($m) {
                'Policies'  { Invoke-EMUndoPolicies -Fallback:$fallback }
                'Block'     { Invoke-EMUndoBlock }
                'Shortcuts' { Invoke-EMUndoShortcuts }
                'Tasks'     { Invoke-EMUndoTasks -Fallback:$fallback }
                'Services'  { Invoke-EMUndoServices -Fallback:$fallback }
                'Hosts'     { Invoke-EMUndoHosts }
            }
            $Script:State.Modules.Remove($m)
            Write-EMLog "$title : $msg" OK
            [void]$results.Add((New-EMResult $m 'OK' "$msg"))
        } catch {
            Write-EMLog "$title : $($_.Exception.Message)" ERROR
            [void]$results.Add((New-EMResult $m 'ERROR' $_.Exception.Message))
        }
        Save-EMState
    }

    if ($Full) {
        Set-EMProgress 90 'Nettoyage final…'
        $legacy = @(Invoke-EMLegacyRepair)
        if ($legacy.Count -gt 0) { [void]$results.Add((New-EMResult 'Legacy' 'OK' "$($legacy.Count) résidu(s) de la v2 nettoyé(s)")) }
        $errors = @($results | Where-Object { $_.Status -eq 'ERROR' }).Count
        if ($errors -eq 0) {
            Remove-EMMarker
            Write-EMLog 'Microsoft Edge est restauré dans son état d''origine.' OK
        }
    } elseif ($Script:State.Modules.Count -gt 0) {
        Set-EMMarkerValue -Name 'Modules' -Value (@($Script:State.Modules) -join ',')
    }
    if ($results.Count -eq 0) {
        Write-EMLog 'Aucune modification à annuler : Edge est déjà dans son état par défaut.' OK
        [void]$results.Add((New-EMResult 'Policies' 'OK' 'Aucune modification à annuler'))
    }
    Set-EMProgress 100 'Terminé'
    return New-EMActionResult 'Enable' $results
}

function Invoke-EMRepair {
    Write-EMLog 'Réparation des résidus de la version 2.0' STEP
    Initialize-EMDataRoot
    $Script:State = Read-EMState
    $done = @(Invoke-EMLegacyRepair -Explicit)
    if ($done.Count -eq 0) {
        Write-EMLog 'Aucun résidu détecté : rien à réparer.' OK
        return New-EMActionResult 'Repair' @((New-EMResult 'Legacy' 'OK' 'Aucun résidu détecté'))
    }
    return New-EMActionResult 'Repair' @((New-EMResult 'Legacy' 'OK' "$($done.Count) élément(s) réparé(s)"))
}

function Invoke-EMCleanUserData {
    Write-EMLog 'Suppression des données de navigation Edge' STEP
    $targets = @('Edge', 'Edge Beta', 'Edge Dev', 'Edge SxS') |
        ForEach-Object { Join-Path $env:LOCALAPPDATA "Microsoft\$_\User Data" } |
        Where-Object { Test-Path -LiteralPath $_ }
    if (-not $targets) {
        Write-EMLog 'Aucune donnée de navigation Edge pour cet utilisateur.' OK
        return New-EMActionResult 'CleanUserData' @((New-EMResult 'Data' 'OK' 'Aucune donnée Edge trouvée'))
    }
    if (-not $Force -and -not $Bridge) {
        if ($Silent) { throw 'Confirmation requise : relancez avec -Force pour supprimer les données sans question.' }
        Write-Host ''
        Write-Host "  Favoris, mots de passe, historique et extensions Edge de $env:USERNAME seront DÉFINITIVEMENT supprimés." -ForegroundColor Yellow
        $answer = Read-Host '  Confirmez en tapant OUI'
        if ($answer -cne 'OUI') {
            Write-EMLog 'Suppression annulée.' WARN
            return New-EMActionResult 'CleanUserData' @((New-EMResult 'Data' 'WARN' 'Annulé par l''utilisateur'))
        }
    }
    [void](Stop-EMEdgeProcesses)
    $freed = 0
    $results = New-Object System.Collections.ArrayList
    foreach ($t in $targets) {
        try {
            $size = (Get-ChildItem -LiteralPath $t -Recurse -File -Force -ErrorAction SilentlyContinue | Measure-Object -Property Length -Sum).Sum
            Remove-Item -LiteralPath $t -Recurse -Force
            $freed += [double]$size
            Write-EMLog "Supprimé : $t" OK
        } catch {
            Write-EMLog "Échec de la suppression de $t : $($_.Exception.Message)" ERROR
            [void]$results.Add((New-EMResult 'Data' 'ERROR' $_.Exception.Message))
        }
    }
    $mb = [Math]::Round($freed / 1MB, 1)
    [void]$results.Add((New-EMResult 'Data' 'OK' "$mb Mo libérés"))
    return New-EMActionResult 'CleanUserData' $results
}

# ═══════════════════════════════════════════════════════════════════════════
#   CONSOLE (utilisation directe du script)
# ═══════════════════════════════════════════════════════════════════════════

function Show-EMBanner {
    Write-Host ''
    Write-Host '  ════════════════════════════════════════════════════════════════' -ForegroundColor DarkCyan
    Write-Host "   EDGE MANAGER $Script:EngineVersion" -ForegroundColor White -NoNewline
    Write-Host '   ·   Gestionnaire avancé de Microsoft Edge' -ForegroundColor Gray
    Write-Host '   Hell Optimizer · https://helloptimizer.fr/software/edge-manager' -ForegroundColor DarkGray
    Write-Host '  ════════════════════════════════════════════════════════════════' -ForegroundColor DarkCyan
}

function Get-EMOverallText {
    param($Status)
    switch ($Status.Overall) {
        'Protected' { return @('Microsoft Edge est désactivé', 'Green') }
        'Partial'   { return @('Protection partielle', 'Yellow') }
        default     {
            if ($Status.Edge.Installed) { return @('Microsoft Edge est actif (aucune protection)', 'Red') }
            return @("Microsoft Edge n'est pas installé (réinstallation possible)", 'Cyan')
        }
    }
}

function Show-EMStatus {
    param($Status)
    $o = Get-EMOverallText $Status
    Write-Host ''
    Write-Host '  ÉTAT  ' -ForegroundColor Black -BackgroundColor $o[1] -NoNewline
    Write-Host "  $($o[0])" -ForegroundColor $o[1]
    Write-Host ''
    $edgeText = if ($Status.Edge.Installed) { "$($Status.Edge.Version) ($($Status.Edge.Channels))" } else { 'Non installé' }
    $wvText = if ($Status.WebView2.Installed) { $Status.WebView2.Version } else { 'Absent' }
    $brText = if ($Status.DefaultBrowser.Name) { $Status.DefaultBrowser.Name } else { 'Non défini' }
    foreach ($row in @(@('Microsoft Edge', $edgeText), @('WebView2 Runtime', $wvText), @('Navigateur par défaut', $brText),
                       @('Processus Edge actifs', [string]$Status.EdgeProcesses), @('Système', $Status.OsName))) {
        Write-Host ('   {0,-24}' -f $row[0]) -ForegroundColor Gray -NoNewline
        Write-Host $row[1]
    }
    if ($Status.DefaultBrowser.IsEdge) {
        Write-Host '   [!] Edge est votre navigateur par défaut : choisissez-en un autre avant de le désactiver.' -ForegroundColor Yellow
    }
    Write-Host ''
    Write-Host '  MODULES' -ForegroundColor Cyan
    foreach ($m in $Status.Modules) {
        $label, $color = switch ($m.State) {
            'Applied'       { 'Appliqué', 'Green' }
            'Partial'       { 'Partiel', 'Yellow' }
            'NotApplicable' { 'Sans objet', 'DarkGray' }
            default         { 'Non appliqué', 'Gray' }
        }
        Write-Host ('   {0,-26}' -f $m.Title) -NoNewline
        Write-Host ('{0,-14}' -f $label) -ForegroundColor $color -NoNewline
        Write-Host $m.Detail -ForegroundColor DarkGray
    }
    if (@($Status.Legacy).Count -gt 0) {
        Write-Host ''
        Write-Host '  RÉSIDUS DE LA VERSION 2.0' -ForegroundColor Yellow
        foreach ($l in $Status.Legacy) { Write-Host "   - $($l.Description)" -ForegroundColor Yellow }
        Write-Host '   Utilisez l''option « Réparer » (ou -Action Repair) pour les nettoyer.' -ForegroundColor DarkYellow
    }
    if ($Status.LastApplied) {
        Write-Host ''
        Write-Host "   Dernière application : $($Status.LastApplied)  -  modules : $(@($Status.AppliedModules | ForEach-Object { $Script:ModuleTitles[$_] }) -join ', ')" -ForegroundColor DarkGray
    }
    Write-Host ''
}

function Show-EMActionResult {
    param($Result)
    Write-Host ''
    if ($Result.Success) {
        Write-Host '  Opération terminée avec succès.' -ForegroundColor Green
    } elseif ($Result.ExitCode -eq 2) {
        Write-Host "  Opération terminée avec $($Result.Errors) erreur(s)." -ForegroundColor Yellow
    } else {
        Write-Host '  L''opération a échoué.' -ForegroundColor Red
    }
    Write-Host "  Journal : $Script:LogFile" -ForegroundColor DarkGray
    Write-Host ''
}

function Invoke-EMElevated {
    param([string]$ForAction)
    if (-not $PSCommandPath) {
        Write-EMLog 'Droits administrateur requis.' ERROR
        return 3
    }
    if ($Silent) {
        Write-EMLog 'Droits administrateur requis : exécutez ce script depuis une console administrateur.' ERROR
        return 3
    }
    $argList = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', ('"{0}"' -f $PSCommandPath), '-Action', $ForAction)
    if ($Modules) { $argList += @('-Modules', ((Resolve-EMModules) -join ',')) }
    elseif ($Methods) { $argList += @('-Methods', $Methods) }
    else { $argList += @('-Preset', $Preset) }
    if ($RestorePoint) { $argList += '-RestorePoint' }
    if ($Force) { $argList += '-Force' }
    if ($RedirectorSource) { $argList += @('-RedirectorSource', ('"{0}"' -f $RedirectorSource)) }
    if ($LogPath) { $argList += @('-LogPath', ('"{0}"' -f $LogPath)) }
    $argList += @('-SearchEngine', $SearchEngine)
    if ($ForAction -ne 'Menu') { $argList += '-PauseAtEnd' }
    Write-Host ''
    Write-Host '  Élévation des privilèges (contrôle de compte d''utilisateur)…' -ForegroundColor Gray
    try {
        $p = Start-Process -FilePath 'powershell.exe' -ArgumentList $argList -Verb RunAs -PassThru -Wait
        return $p.ExitCode
    } catch {
        Write-Host '  Élévation refusée : aucune modification effectuée.' -ForegroundColor Red
        return 3
    }
}

function Invoke-EMConsoleAction {
    param([string]$Name, [string[]]$Selected)
    switch ($Name) {
        'Disable'       { return Invoke-EMDisable -Selected $Selected }
        'Enable'        { return Invoke-EMEnable -Selected $(if ($Modules -or $Methods) { $Selected } else { $Script:AllModules }) -Full (-not ($Modules -or $Methods)) }
        'Repair'        { return Invoke-EMRepair }
        'CleanUserData' { return Invoke-EMCleanUserData }
    }
}

function Start-EMMenu {
    $isAdmin = Test-EMAdmin
    if (-not $isAdmin) {
        Clear-Host
        Show-EMBanner
        Write-Host ''
        Write-Host '  Les modifications nécessitent les droits administrateur.' -ForegroundColor Yellow
        $a = Read-Host '  Relancer en tant qu''administrateur ? (O/N)'
        if ($a -match '^(o|oui|y|yes)$') { return Invoke-EMElevated -ForAction 'Menu' }
    }
    while ($true) {
        Clear-Host
        Show-EMBanner
        $s = Get-EMStatus
        $o = Get-EMOverallText $s
        Write-Host ''
        Write-Host '   État actuel : ' -ForegroundColor Gray -NoNewline
        Write-Host $o[0] -ForegroundColor $o[1]
        if (@($s.Legacy).Count -gt 0) { Write-Host "   [!] $(@($s.Legacy).Count) résidu(s) de la version 2.0 détecté(s)" -ForegroundColor Yellow }
        if (-not $isAdmin) { Write-Host '   Mode lecture seule (non administrateur)' -ForegroundColor DarkYellow }
        Write-Host ''
        Write-Host '   [1]  Afficher l''état détaillé'
        Write-Host '   [2]  Désactiver Edge  -  profil Recommandé' -ForegroundColor $(if ($isAdmin) { 'White' } else { 'DarkGray' })
        Write-Host '   [3]  Désactiver Edge  -  profil Strict (bloque aussi les mises à jour WebView2)' -ForegroundColor $(if ($isAdmin) { 'White' } else { 'DarkGray' })
        Write-Host '   [4]  Restaurer Edge' -ForegroundColor $(if ($isAdmin) { 'White' } else { 'DarkGray' })
        Write-Host '   [5]  Réparer les résidus de la version 2.0' -ForegroundColor $(if ($isAdmin) { 'White' } else { 'DarkGray' })
        Write-Host '   [6]  Supprimer les données de navigation Edge'
        Write-Host '   [Q]  Quitter'
        Write-Host ''
        $choice = (Read-Host '   Votre choix').Trim().ToUpperInvariant()
        if ($choice -in @('Q', '')) { return 0 }
        if ($choice -eq '1') {
            Show-EMStatus $s
            [void](Read-Host '   Entrée pour revenir au menu')
            continue
        }
        if ($choice -in @('2', '3', '4', '5') -and -not $isAdmin) {
            Write-Host '   Droits administrateur requis pour cette action.' -ForegroundColor Red
            Start-Sleep -Seconds 2
            continue
        }
        $r = switch ($choice) {
            '2' { Invoke-EMDisable -Selected $Script:Presets.Recommended }
            '3' { Invoke-EMDisable -Selected $Script:Presets.Strict }
            '4' { Invoke-EMEnable -Selected $Script:AllModules -Full $true }
            '5' { Invoke-EMRepair }
            '6' { Invoke-EMCleanUserData }
            default { $null }
        }
        if ($r) {
            Show-EMActionResult $r
            [void](Read-Host '   Entrée pour revenir au menu')
        }
    }
}

function Invoke-EMConsole {
    if ($Action -eq 'Menu') { return Start-EMMenu }
    if ($Action -eq 'Status') {
        $s = Get-EMStatus
        if ($Json) {
            $Script:PendingOutput = ConvertTo-Json -InputObject $s -Depth 5
            return 0
        }
        Show-EMBanner
        Show-EMStatus $s
        return 0
    }
    if (-not $Silent) { Show-EMBanner }
    if ($Action -ne 'CleanUserData' -and -not (Test-EMAdmin)) { return Invoke-EMElevated -ForAction $Action }
    $selected = @(Resolve-EMModules)
    $r = Invoke-EMConsoleAction -Name $Action -Selected $selected
    if (-not $Silent) { Show-EMActionResult $r }
    return $r.ExitCode
}

# ═══════════════════════════════════════════════════════════════════════════
#   POINT D'ENTRÉE
# ═══════════════════════════════════════════════════════════════════════════

# Chargement par dot-sourcing (tests) : uniquement les fonctions
if ($MyInvocation.InvocationName -eq '.') { return }

if ($Bridge) {
    # Mode intégré (EdgeManager.exe) : renvoie des objets à l'interface
    switch ($Action) {
        'Status'        { if ($Json) { ConvertTo-Json -InputObject (Get-EMStatus) -Depth 5 } else { Get-EMStatus } }
        'Disable' {
            Assert-EMAdmin
            Invoke-EMDisable -Selected @(Resolve-EMModules)
        }
        'Enable'        {
            Assert-EMAdmin
            if ($Modules) { Invoke-EMEnable -Selected @(Resolve-EMModules) -Full $false }
            else { Invoke-EMEnable -Selected $Script:AllModules -Full $true }
        }
        'Repair' {
            Assert-EMAdmin
            Invoke-EMRepair
        }
        'CleanUserData' { Invoke-EMCleanUserData }
        default         { throw "Action non prise en charge en mode intégré : $Action" }
    }
    return
}

$exitCode = 1
$Script:PendingOutput = $null
try {
    $exitCode = [int](@(Invoke-EMConsole)[-1])
} catch {
    Write-EMLog $_.Exception.Message ERROR
    $exitCode = 1
}
if ($Script:PendingOutput) { Write-Output $Script:PendingOutput }
if ($PauseAtEnd -and -not $Silent) { [void](Read-Host '  Appuyez sur Entrée pour fermer') }
exit $exitCode
