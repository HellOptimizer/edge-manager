<#
.SYNOPSIS
    Gestionnaire avancé de Microsoft Edge - Helloptimizer.fr
.DESCRIPTION
    Script professionnel couvrant Edge Chromium, Edge Legacy, futures versions
    Méthodes multiples : GPO, AppLocker, IFEO, WinDefender ASR, Hosts, Services
.PARAMETER Action
    Disable : Désactive Edge complètement (toutes méthodes)
    Enable  : Restaure Edge à son état par défaut
    Status  : Affiche l'état détaillé sans modification
.PARAMETER Methods
    All     : Toutes les méthodes (défaut)
    Registry: Uniquement registre et GPO
    Tasks   : Uniquement tâches planifiées
    Service : Uniquement services système
    Advanced: Méthodes avancées (IFEO, ASR, Hosts)
.EXAMPLE
    .\Manage-EdgeState.ps1 -Action Disable
    .\Manage-EdgeState.ps1 -Action Enable
    .\Manage-EdgeState.ps1 -Action Status
.NOTES
    Version: 2.0 - 
    Compatible: Windows 10/11 (Toutes versions)
    Gère: Edge Chromium + Edge Legacy + Futures versions
#>

[CmdletBinding()]
param(
    [Parameter(Mandatory=$true)]
    [ValidateSet("Disable", "Enable", "Status")]
    [string]$Action,
    
    [ValidateSet("All", "Registry", "Tasks", "Service", "Advanced")]
    [string]$Methods = "All",
    
    [string]$LogPath = "C:\Temp\EdgeManager.log",
    
    [switch]$Force
)

# ═══════════════════════════════════════════════════════════════
#                    CONFIGURATION AVANCÉE
# ═══════════════════════════════════════════════════════════════

$Script:Config = @{
    Version = "2.0"
    BackupPath = "C:\Temp\EdgeManager_Backup"
    HostsFile = "$env:SystemRoot\System32\drivers\etc\hosts"
}

# Chemins Edge (Chromium + Legacy + Futures versions)
$Script:EdgePaths = @{
    # Edge Chromium
    Edge86           = "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe"
    Edge64           = "$env:ProgramFiles\Microsoft\Edge\Application\msedge.exe"
    EdgeBeta86       = "${env:ProgramFiles(x86)}\Microsoft\Edge Beta\Application\msedge.exe"
    EdgeBeta64       = "$env:ProgramFiles\Microsoft\Edge Beta\Application\msedge.exe"
    EdgeDev86        = "${env:ProgramFiles(x86)}\Microsoft\Edge Dev\Application\msedge.exe"
    EdgeDev64        = "$env:ProgramFiles\Microsoft\Edge Dev\Application\msedge.exe"
    EdgeCanary       = "$env:LOCALAPPDATA\Microsoft\Edge SxS\Application\msedge.exe"
    
    # Edge Legacy (Windows 10 ancien)
    EdgeLegacy       = "$env:SystemRoot\SystemApps\Microsoft.MicrosoftEdge_8wekyb3d8bbwe"
    EdgeHTML         = "$env:SystemRoot\System32\MicrosoftEdgeCP.exe"
    
    # Composants
    EdgeUpdate       = "${env:ProgramFiles(x86)}\Microsoft\EdgeUpdate\MicrosoftEdgeUpdate.exe"
    EdgeWebView      = "${env:ProgramFiles(x86)}\Microsoft\EdgeWebView\Application"
    EdgeCore         = "${env:ProgramFiles(x86)}\Microsoft\EdgeCore"
}

# Services Edge (actuels et futurs)
$Script:EdgeServices = @(
    "edgeupdate"           # Service de mise à jour
    "edgeupdatem"          # Service de mise à jour (mode machine)
    "MicrosoftEdgeElevationService"
    "EdgeUpdate"
    "EdgeUpdatem"
)

# Tâches planifiées (pattern matching pour futures versions)
$Script:TaskPatterns = @(
    "MicrosoftEdge*"
    "EdgeUpdate*"
    "*Edge*Update*"
    "*Edge*Browser*"
)

# Clés de registre (complètes)
$Script:RegistryConfig = @{
    # === DÉSACTIVATION VIA GPO (Méthode officielle) ===
    EdgeUpdate_Policy       = "HKLM:\SOFTWARE\Policies\Microsoft\EdgeUpdate"
    Edge_Policy            = "HKLM:\SOFTWARE\Policies\Microsoft\Edge"
    Edge_Recommended       = "HKLM:\SOFTWARE\Policies\Microsoft\Edge\Recommended"
    
    # === DÉSACTIVATION SYSTÈME ===
    Edge_WOW6432          = "HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate"
    Edge_ClientState      = "HKLM:\SOFTWARE\Microsoft\EdgeUpdate\ClientState"
    Edge_Clients          = "HKLM:\SOFTWARE\Microsoft\EdgeUpdate\Clients"
    
    # === DÉSACTIVATION UTILISATEUR ===
    Edge_User             = "HKCU:\Software\Microsoft\Edge"
    Edge_UserPolicy       = "HKCU:\Software\Policies\Microsoft\Edge"
    
    # === EDGE LEGACY ===
    EdgeHTML_Policy       = "HKLM:\SOFTWARE\Policies\Microsoft\MicrosoftEdge"
    EdgeHTML_Main         = "HKCU:\Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppContainer\Storage\microsoft.microsoftedge_8wekyb3d8bbwe\MicrosoftEdge\Main"
    
    # === ASSOCIATIONS DE FICHIERS ===
    HTTP_Association      = "HKCU:\Software\Microsoft\Windows\Shell\Associations\UrlAssociations\http\UserChoice"
    HTTPS_Association     = "HKCU:\Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice"
    HTM_Association       = "HKCU:\Software\Microsoft\Windows\Shell\Associations\FileAssociations\.htm\UserChoice"
    HTML_Association      = "HKCU:\Software\Microsoft\Windows\Shell\Associations\FileAssociations\.html\UserChoice"
    
    # === PROTECTION CONTRE RÉINSTALLATION ===
    Uninstall_Edge        = "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Microsoft Edge"
    Appx_Edge             = "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Appx\AppxAllUserStore"
    
    # === MARKER DE DÉSACTIVATION ===
    EdgeManager           = "HKLM:\SOFTWARE\EdgeManager"
}

# Domaines Edge à bloquer (hosts file)
$Script:EdgeDomains = @(
    "msedge.api.cdp.microsoft.com"
    "edge.microsoft.com"
    "edgeassetservice.azureedge.net"
    "msedgeextensions.com"
    "edgeservices.bing.com"
    "assets.msn.com"
    "edgeassetservice.azurewebsites.net"
    "iecvlist.microsoft.com"
)

# Processus Edge à surveiller
$Script:EdgeProcessNames = @(
    "msedge*"
    "MicrosoftEdge*"
    "edge*"
    "EdgeUpdate*"
)

# ═══════════════════════════════════════════════════════════════
#                    FONCTIONS UTILITAIRES
# ═══════════════════════════════════════════════════════════════

function Write-Log {
    param(
        [Parameter(Mandatory=$true)]
        [string]$Message,
        [ValidateSet("INFO", "SUCCESS", "WARNING", "ERROR", "DEBUG")]
        [string]$Level = "INFO"
    )
    
    $timestamp = Get-Date -Format "yyyy-MM-dd HH:mm:ss"
    $logMessage = "[$timestamp] [$Level] $Message"
    
    $logDir = Split-Path -Path $LogPath -Parent
    if (-not (Test-Path $logDir)) {
        New-Item -ItemType Directory -Path $logDir -Force | Out-Null
    }
    
    Add-Content -Path $LogPath -Value $logMessage -ErrorAction SilentlyContinue
    
    $color = switch ($Level) {
        "SUCCESS" { "Green" }
        "WARNING" { "Yellow" }
        "ERROR"   { "Red" }
        "DEBUG"   { "Gray" }
        default   { "White" }
    }
    
    Write-Host $logMessage -ForegroundColor $color
}

function Test-AdminRights {
    $currentUser = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = New-Object Security.Principal.WindowsPrincipal($currentUser)
    return $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

function Start-ElevatedProcess {
    Write-Log "Redémarrage avec privilèges administrateur..." -Level WARNING
    
    $params = "-NoProfile -ExecutionPolicy Bypass -File `"$PSCommandPath`" -Action $Action"
    if ($Methods -ne "All") { $params += " -Methods $Methods" }
    if ($Force) { $params += " -Force" }
    $params += " -LogPath `"$LogPath`""
    
    Start-Process -FilePath "powershell.exe" -ArgumentList $params -Verb RunAs -Wait
    exit
}

function Show-Header {
    param([string]$Text)
    Write-Host ""
    Write-Host ("═" * 75) -ForegroundColor Cyan
    Write-Host "  $Text" -ForegroundColor Yellow
    Write-Host ("═" * 75) -ForegroundColor Cyan
}

function New-RegistryBackup {
    param([string]$KeyPath)
    
    if (-not (Test-Path $Script:Config.BackupPath)) {
        New-Item -ItemType Directory -Path $Script:Config.BackupPath -Force | Out-Null
    }
    
    $backupFile = Join-Path $Script:Config.BackupPath "$(Split-Path $KeyPath -Leaf)_$(Get-Date -Format 'yyyyMMdd_HHmmss').reg"
    
    try {
        reg export $KeyPath.Replace("HKLM:\", "HKLM\").Replace("HKCU:\", "HKCU\") $backupFile /y 2>$null
        Write-Log "Sauvegarde créée: $backupFile" -Level DEBUG
    } catch {
        Write-Log "Impossible de sauvegarder: $KeyPath" -Level WARNING
    }
}

# ═══════════════════════════════════════════════════════════════
#                    DÉTECTION EDGE
# ═══════════════════════════════════════════════════════════════

function Get-EdgeInstallations {
    $installations = @()
    
    foreach ($key in $Script:EdgePaths.Keys) {
        $path = $Script:EdgePaths[$key]
        if (Test-Path $path) {
            $version = "Unknown"
            
            if ($path -like "*.exe") {
                try {
                    $version = (Get-Item $path).VersionInfo.FileVersion
                } catch {}
            }
            
            $installations += [PSCustomObject]@{
                Type    = $key
                Path    = $path
                Version = $version
                Exists  = $true
            }
        }
    }
    
    return $installations
}

function Get-EdgeProcesses {
    $processes = @()
    
    foreach ($pattern in $Script:EdgeProcessNames) {
        $procs = Get-Process -Name $pattern -ErrorAction SilentlyContinue
        if ($procs) {
            $processes += $procs
        }
    }
    
    return $processes | Select-Object -Unique
}

function Stop-AllEdgeProcesses {
    $processes = Get-EdgeProcesses
    
    if ($processes) {
        Write-Log "Arrêt de $(($processes | Measure-Object).Count) processus Edge..." -Level INFO
        
        foreach ($proc in $processes) {
            try {
                Stop-Process -Id $proc.Id -Force -ErrorAction Stop
                Write-Log "✓ Arrêté: $($proc.Name) (PID: $($proc.Id))" -Level SUCCESS
            } catch {
                Write-Log "✗ Échec: $($proc.Name) - $($_.Exception.Message)" -Level ERROR
            }
        }
        
        Start-Sleep -Seconds 3
    }
}

# ═══════════════════════════════════════════════════════════════
#            MÉTHODE 1 : REGISTRE ET GPO (Officiel)
# ═══════════════════════════════════════════════════════════════

function Disable-EdgeViaRegistry {
    Show-Header "MÉTHODE 1 : Désactivation via Registre et GPO"
    
    # Sauvegarder les clés avant modification
    foreach ($key in $Script:RegistryConfig.Values) {
        if (Test-Path $key) {
            New-RegistryBackup -KeyPath $key
        }
    }
    
    # === 1. DÉSACTIVATION DES MISES À JOUR ===
    Write-Log "Configuration des stratégies de mise à jour..." -Level INFO
    
    $updateKey = $Script:RegistryConfig.EdgeUpdate_Policy
    if (-not (Test-Path $updateKey)) {
        New-Item -Path $updateKey -Force | Out-Null
    }
    
    $updateSettings = @{
        "UpdateDefault"                                     = 0  # Désactiver toutes les mises à jour
        "Update{56EB18F8-B008-4CBD-B6D2-8C97FE7E9062}"     = 0  # Edge Stable
        "Update{2CD8A007-E189-409D-A2C8-9AF4EF3C72AA}"     = 0  # Edge Beta
        "Update{0D50BFEC-CD6A-4F9A-964C-C7416E3ACB10}"     = 0  # Edge Dev
        "Update{65C35B14-6C1D-4122-AC46-7148CC9D6497}"     = 0  # Edge Canary
        "InstallDefault"                                    = 0  # Bloquer installation
        "AutoUpdateCheckPeriodMinutes"                      = 0  # Désactiver vérification auto
    }
    
    foreach ($name in $updateSettings.Keys) {
        Set-ItemProperty -Path $updateKey -Name $name -Value $updateSettings[$name] -Type DWord -Force
    }
    
    Write-Log "✓ Stratégies de mise à jour configurées" -Level SUCCESS
    
    # === 2. DÉSACTIVATION FONCTIONNELLE ===
    $edgeKey = $Script:RegistryConfig.Edge_Policy
    if (-not (Test-Path $edgeKey)) {
        New-Item -Path $edgeKey -Force | Out-Null
    }
    
    $edgeSettings = @{
        "HideFirstRunExperience"        = 1  # Masquer première exécution
        "StartupBoostEnabled"           = 0  # Désactiver démarrage rapide
        "BackgroundModeEnabled"         = 0  # Désactiver mode arrière-plan
        "EdgePreloadEnabled"            = 0  # Désactiver préchargement
        "DefaultBrowserSettingEnabled"  = 0  # Empêcher navigateur par défaut
        "EdgeAssetDeliveryServiceEnabled" = 0  # Désactiver service assets
        "EdgeCollectionsEnabled"        = 0  # Désactiver collections
        "EdgeShoppingAssistantEnabled"  = 0  # Désactiver assistant shopping
        "EdgeEnhanceImagesEnabled"      = 0  # Désactiver amélioration images
        "PersonalizationReportingEnabled" = 0  # Désactiver rapport personnalisation
        "DiagnosticData"                = 0  # Désactiver télémétrie
        "UserFeedbackAllowed"           = 0  # Désactiver feedback
    }
    
    foreach ($name in $edgeSettings.Keys) {
        Set-ItemProperty -Path $edgeKey -Name $name -Value $edgeSettings[$name] -Type DWord -Force
    }
    
    Write-Log "✓ Stratégies Edge configurées" -Level SUCCESS
    
    # === 3. PROTECTION WOW6432 (32-bit sur 64-bit) ===
    $wow64Key = $Script:RegistryConfig.Edge_WOW6432
    if (-not (Test-Path $wow64Key)) {
        New-Item -Path $wow64Key -Force | Out-Null
    }
    Set-ItemProperty -Path $wow64Key -Name "UpdateDefault" -Value 0 -Type DWord -Force
    
    # === 4. DÉSACTIVATION EDGE LEGACY (si présent) ===
    $legacyKey = $Script:RegistryConfig.EdgeHTML_Policy
    if (-not (Test-Path $legacyKey)) {
        New-Item -Path $legacyKey -Force | Out-Null
    }
    Set-ItemProperty -Path $legacyKey -Name "AllowPrelaunch" -Value 0 -Type DWord -Force
    Set-ItemProperty -Path $legacyKey -Name "AllowTabPreloading" -Value 0 -Type DWord -Force
    
    Write-Log "✓ Configuration registre terminée ($(($updateSettings.Count + $edgeSettings.Count)) paramètres)" -Level SUCCESS
}

function Enable-EdgeViaRegistry {
    Show-Header "MÉTHODE 1 : Restauration Registre et GPO"
    
    Write-Log "Suppression des stratégies Edge..." -Level INFO
    
    $keysToClean = @(
        $Script:RegistryConfig.EdgeUpdate_Policy
        $Script:RegistryConfig.Edge_Policy
        $Script:RegistryConfig.Edge_Recommended
        $Script:RegistryConfig.Edge_UserPolicy
        $Script:RegistryConfig.EdgeHTML_Policy
    )
    
    foreach ($key in $keysToClean) {
        if (Test-Path $key) {
            try {
                Remove-Item -Path $key -Recurse -Force -ErrorAction Stop
                Write-Log "✓ Clé supprimée: $key" -Level SUCCESS
            } catch {
                Write-Log "✗ Erreur suppression: $key" -Level WARNING
            }
        }
    }
}

# ═══════════════════════════════════════════════════════════════
#        MÉTHODE 2 : TÂCHES PLANIFIÉES ET SERVICES
# ═══════════════════════════════════════════════════════════════

function Disable-EdgeTasksAndServices {
    Show-Header "MÉTHODE 2 : Tâches planifiées et Services"
    
    # === TÂCHES PLANIFIÉES ===
    Write-Log "Désactivation des tâches planifiées Edge..." -Level INFO
    
    $disabledTasks = 0
    
    foreach ($pattern in $Script:TaskPatterns) {
        try {
            $tasks = Get-ScheduledTask | Where-Object { $_.TaskName -like $pattern }
            
            foreach ($task in $tasks) {
                if ($task.State -ne "Disabled") {
                    Disable-ScheduledTask -TaskName $task.TaskName -ErrorAction Stop | Out-Null
                    Write-Log "✓ Tâche désactivée: $($task.TaskName)" -Level SUCCESS
                    $disabledTasks++
                }
            }
        } catch {
            Write-Log "✗ Erreur tâche $pattern : $($_.Exception.Message)" -Level WARNING
        }
    }
    
    Write-Log "Total: $disabledTasks tâches désactivées" -Level INFO
    
    # === SERVICES SYSTÈME ===
    Write-Log "Désactivation des services Edge..." -Level INFO
    
    $disabledServices = 0
    
    foreach ($serviceName in $Script:EdgeServices) {
        try {
            $service = Get-Service -Name $serviceName -ErrorAction SilentlyContinue
            
            if ($service) {
                if ($service.Status -eq "Running") {
                    Stop-Service -Name $serviceName -Force -ErrorAction Stop
                    Write-Log "✓ Service arrêté: $serviceName" -Level SUCCESS
                }
                
                Set-Service -Name $serviceName -StartupType Disabled -ErrorAction Stop
                Write-Log "✓ Service désactivé: $serviceName" -Level SUCCESS
                $disabledServices++
            }
        } catch {
            Write-Log "✗ Erreur service $serviceName : $($_.Exception.Message)" -Level WARNING
        }
    }
    
    Write-Log "Total: $disabledServices services désactivés" -Level INFO
}

function Enable-EdgeTasksAndServices {
    Show-Header "MÉTHODE 2 : Restauration Tâches et Services"
    
    # === TÂCHES PLANIFIÉES ===
    Write-Log "Réactivation des tâches planifiées..." -Level INFO
    
    foreach ($pattern in $Script:TaskPatterns) {
        try {
            $tasks = Get-ScheduledTask | Where-Object { $_.TaskName -like $pattern }
            
            foreach ($task in $tasks) {
                if ($task.State -eq "Disabled") {
                    Enable-ScheduledTask -TaskName $task.TaskName -ErrorAction Stop | Out-Null
                    Write-Log "✓ Tâche réactivée: $($task.TaskName)" -Level SUCCESS
                }
            }
        } catch {}
    }
    
    # === SERVICES ===
    Write-Log "Réactivation des services..." -Level INFO
    
    foreach ($serviceName in $Script:EdgeServices) {
        try {
            $service = Get-Service -Name $serviceName -ErrorAction SilentlyContinue
            
            if ($service -and $service.StartType -eq "Disabled") {
                Set-Service -Name $serviceName -StartupType Manual -ErrorAction Stop
                Write-Log "✓ Service réactivé: $serviceName" -Level SUCCESS
            }
        } catch {}
    }
}

# ═══════════════════════════════════════════════════════════════
#        MÉTHODE 3 : MÉTHODES AVANCÉES (IFEO, ASR, Hosts)
# ═══════════════════════════════════════════════════════════════

function Disable-EdgeAdvanced {
    Show-Header "MÉTHODE 3 : Méthodes avancées de blocage"
    
    # === 1. IMAGE FILE EXECUTION OPTIONS (IFEO) ===
    Write-Log "Configuration IFEO (Image File Execution Options)..." -Level INFO
    
    $ifeoBase = "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options"
    $edgeExecutables = @("msedge.exe", "MicrosoftEdge.exe", "MicrosoftEdgeCP.exe", "MicrosoftEdgeSH.exe")
    
    foreach ($exe in $edgeExecutables) {
        try {
            $ifeoPath = Join-Path $ifeoBase $exe
            if (-not (Test-Path $ifeoPath)) {
                New-Item -Path $ifeoPath -Force | Out-Null
            }
            
            # Rediriger vers un programme inoffensif (notepad avec exit immédiat)
            Set-ItemProperty -Path $ifeoPath -Name "Debugger" -Value "$env:SystemRoot\System32\cmd.exe /c exit" -Type String -Force
            Write-Log "✓ IFEO configuré: $exe" -Level SUCCESS
        } catch {
            Write-Log "✗ Erreur IFEO $exe : $($_.Exception.Message)" -Level WARNING
        }
    }
    
    # === 2. HOSTS FILE (Blocage DNS) ===
    Write-Log "Configuration du fichier HOSTS..." -Level INFO
    
    try {
        # Sauvegarder le hosts actuel
        $hostsBackup = "$($Script:Config.BackupPath)\hosts_$(Get-Date -Format 'yyyyMMdd_HHmmss').bak"
        if (-not (Test-Path $Script:Config.BackupPath)) {
            New-Item -ItemType Directory -Path $Script:Config.BackupPath -Force | Out-Null
        }
        Copy-Item -Path $Script:Config.HostsFile -Destination $hostsBackup -Force
        
        $hostsContent = Get-Content $Script:Config.HostsFile -ErrorAction Stop
        $newEntries = @()
        $marker = "# === Edge Manager Block ==="
        
        # Vérifier si déjà présent
        if ($hostsContent -notcontains $marker) {
            $newEntries += ""
            $newEntries += $marker
            foreach ($domain in $Script:EdgeDomains) {
                $newEntries += "127.0.0.1    $domain"
            }
            $newEntries += "# === End Edge Manager Block ==="
            
            Add-Content -Path $Script:Config.HostsFile -Value ($newEntries -join "`r`n") -Force
            Write-Log "✓ Fichier HOSTS configuré ($(($Script:EdgeDomains).Count) domaines bloqués)" -Level SUCCESS
        } else {
            Write-Log "Hosts déjà configuré, ignoré" -Level INFO
        }
    } catch {
        Write-Log "✗ Erreur configuration HOSTS: $($_.Exception.Message)" -Level ERROR
    }
    
    # === 3. WINDOWS DEFENDER APPLICATION GUARD / ASR ===
    Write-Log "Configuration Windows Defender ASR (Attack Surface Reduction)..." -Level INFO
    
    try {
        # Vérifier si Defender est disponible
        if (Get-Command "Set-MpPreference" -ErrorAction SilentlyContinue) {
            # Règle ASR personnalisée (si disponible)
            $asrKey = "HKLM:\SOFTWARE\Policies\Microsoft\Windows Defender\Windows Defender Exploit Guard\ASR"
            if (-not (Test-Path $asrKey)) {
                New-Item -Path $asrKey -Force | Out-Null
            }
            
            # Activer le mode ASR
            Set-ItemProperty -Path $asrKey -Name "ExploitGuard_ASR_Rules" -Value 1 -Type DWord -Force
            Write-Log "✓ ASR configuré" -Level SUCCESS
        }
    } catch {
        Write-Log "ASR non disponible ou erreur: $($_.Exception.Message)" -Level WARNING
    }
    
    # === 4. APPLOCKER (Configuration avancée) ===
    Write-Log "Configuration AppLocker..." -Level INFO
    
    try {
        $appIdService = Get-Service -Name "AppIDSvc" -ErrorAction SilentlyContinue
        
        if ($appIdService) {
            if ($appIdService.Status -ne "Running") {
                Set-Service -Name "AppIDSvc" -StartupType Automatic -ErrorAction Stop
                Start-Service -Name "AppIDSvc" -ErrorAction Stop
                Write-Log "✓ Service AppIDSvc démarré" -Level SUCCESS
            }
            
            # Créer une règle de blocage via registre
            $appLockerKey = "HKLM:\SOFTWARE\Policies\Microsoft\Windows\SrpV2\Exe"
            if (-not (Test-Path $appLockerKey)) {
                New-Item -Path $appLockerKey -Force | Out-Null
            }
            
            # GUID unique pour la règle
            $ruleGuid = "{EdgeManager-Block-Rule}"
            $ruleKey = Join-Path $appLockerKey $ruleGuid
            
            if (-not (Test-Path $ruleKey)) {
                New-Item -Path $ruleKey -Force | Out-Null
            }
            
            Set-ItemProperty -Path $ruleKey -Name "Value" -Value "<FilePathRule><Conditions><FilePathCondition Path='%PROGRAMFILES%\Microsoft\Edge\**' /></Conditions><Action>Deny</Action></FilePathRule>" -Type String -Force
            
            Write-Log "✓ AppLocker configuré" -Level SUCCESS
        }
    } catch {
        Write-Log "AppLocker non disponible: $($_.Exception.Message)" -Level WARNING
    }
}

function Enable-EdgeAdvanced {
    Show-Header "MÉTHODE 3 : Restauration méthodes avancées"
    
    # === 1. SUPPRESSION IFEO ===
    Write-Log "Suppression IFEO..." -Level INFO
    
    $ifeoBase = "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options"
    $edgeExecutables = @("msedge.exe", "MicrosoftEdge.exe", "MicrosoftEdgeCP.exe", "MicrosoftEdgeSH.exe")
    
    foreach ($exe in $edgeExecutables) {
        $ifeoPath = Join-Path $ifeoBase $exe
        if (Test-Path $ifeoPath) {
            try {
                Remove-Item -Path $ifeoPath -Recurse -Force
                Write-Log "✓ IFEO supprimé: $exe" -Level SUCCESS
            } catch {}
        }
    }
    
    # === 2. NETTOYAGE HOSTS ===
    Write-Log "Nettoyage fichier HOSTS..." -Level INFO
    
    try {
        $hostsContent = Get-Content $Script:Config.HostsFile
        $newContent = @()
        $inBlock = $false
        
        foreach ($line in $hostsContent) {
            if ($line -eq "# === Edge Manager Block ===") {
                $inBlock = $true
                continue
            }
            if ($line -eq "# === End Edge Manager Block ===") {
                $inBlock = $false
                continue
            }
            if (-not $inBlock) {
                $newContent += $line
            }
        }
        
        Set-Content -Path $Script:Config.HostsFile -Value $newContent -Force
        Write-Log "✓ Fichier HOSTS nettoyé" -Level SUCCESS
    } catch {
        Write-Log "✗ Erreur nettoyage HOSTS: $($_.Exception.Message)" -Level WARNING
    }
    
    # === 3. SUPPRESSION APPLOCKER ===
    $appLockerKey = "HKLM:\SOFTWARE\Policies\Microsoft\Windows\SrpV2\Exe\{EdgeManager-Block-Rule}"
    if (Test-Path $appLockerKey) {
        Remove-Item -Path $appLockerKey -Recurse -Force
        Write-Log "✓ AppLocker nettoyé" -Level SUCCESS
    }
}

# ═══════════════════════════════════════════════════════════════
#                MÉTHODE 4 : NETTOYAGE UTILISATEUR
# ═══════════════════════════════════════════════════════════════

function Clear-EdgeUserData {
    Show-Header "MÉTHODE 4 : Nettoyage données utilisateur"
    
    Write-Log "Suppression des données utilisateur Edge..." -Level INFO
    
    $userDataPaths = @(
        "$env:LOCALAPPDATA\Microsoft\Edge"
        "$env:APPDATA\Microsoft\Edge"
        "$env:LOCALAPPDATA\Microsoft\EdgeUpdate"
    )
    
    $deletedItems = 0
    
    foreach ($path in $userDataPaths) {
        if (Test-Path $path) {
            try {
                Remove-Item -Path $path -Recurse -Force -ErrorAction Stop
                Write-Log "✓ Supprimé: $path" -Level SUCCESS
                $deletedItems++
            } catch {
                Write-Log "✗ Échec suppression: $path - $($_.Exception.Message)" -Level WARNING
            }
        }
    }
    
    Write-Log "Total: $deletedItems dossiers supprimés" -Level INFO
}

# ═══════════════════════════════════════════════════════════════
#                    VÉRIFICATION D'ÉTAT
# ═══════════════════════════════════════════════════════════════

function Get-EdgeStatus {
    Show-Header "STATUT ACTUEL DE MICROSOFT EDGE"
    
    Write-Host ""
    Write-Host "📦 INSTALLATIONS DÉTECTÉES :" -ForegroundColor Cyan
    Write-Host ("─" * 75)
    
    $installations = Get-EdgeInstallations
    
    if ($installations) {
        foreach ($install in $installations) {
            Write-Host "  ✓ " -ForegroundColor Green -NoNewline
            Write-Host "$($install.Type)".PadRight(20) -NoNewline
            Write-Host "Version: $($install.Version)".PadRight(25) -NoNewline
            Write-Host "[$($install.Path)]" -ForegroundColor Gray
        }
    } else {
        Write-Host "  Aucune installation Edge détectée" -ForegroundColor Yellow
    }
    
    Write-Host ""
    Write-Host "🔄 PROCESSUS ACTIFS :" -ForegroundColor Cyan
    Write-Host ("─" * 75)
    
    $processes = Get-EdgeProcesses
    
    if ($processes) {
        foreach ($proc in $processes) {
            Write-Host "  ● " -ForegroundColor Red -NoNewline
            Write-Host "$($proc.Name)".PadRight(30) -NoNewline
            Write-Host "PID: $($proc.Id)".PadRight(15) -NoNewline
            Write-Host "Mémoire: $([math]::Round($proc.WorkingSet64/1MB, 2)) MB" -ForegroundColor Gray
        }
    } else {
        Write-Host "  Aucun processus Edge actif" -ForegroundColor Green
    }
    
    Write-Host ""
    Write-Host "⚙️  SERVICES :" -ForegroundColor Cyan
    Write-Host ("─" * 75)
    
    foreach ($serviceName in $Script:EdgeServices) {
        $service = Get-Service -Name $serviceName -ErrorAction SilentlyContinue
        
        if ($service) {
            $statusColor = if ($service.Status -eq "Running") { "Red" } else { "Green" }
            $startTypeColor = if ($service.StartType -eq "Disabled") { "Green" } else { "Yellow" }
            
            Write-Host "  • " -NoNewline
            Write-Host "$serviceName".PadRight(35) -NoNewline
            Write-Host "État: " -NoNewline
            Write-Host "$($service.Status)".PadRight(12) -ForegroundColor $statusColor -NoNewline
            Write-Host "Démarrage: " -NoNewline
            Write-Host "$($service.StartType)" -ForegroundColor $startTypeColor
        }
    }
    
    Write-Host ""
    Write-Host "📋 TÂCHES PLANIFIÉES :" -ForegroundColor Cyan
    Write-Host ("─" * 75)
    
    $taskCount = 0
    foreach ($pattern in $Script:TaskPatterns) {
        $tasks = Get-ScheduledTask | Where-Object { $_.TaskName -like $pattern }
        
        foreach ($task in $tasks) {
            $stateColor = if ($task.State -eq "Disabled") { "Green" } else { "Yellow" }
            Write-Host "  • " -NoNewline
            Write-Host "$($task.TaskName)".PadRight(45) -NoNewline
            Write-Host "$($task.State)" -ForegroundColor $stateColor
            $taskCount++
        }
    }
    
    if ($taskCount -eq 0) {
        Write-Host "  Aucune tâche Edge détectée" -ForegroundColor Green
    }
    
    Write-Host ""
    Write-Host "🔐 STRATÉGIES (GPO) :" -ForegroundColor Cyan
    Write-Host ("─" * 75)
    
    $policyKeys = @(
        $Script:RegistryConfig.EdgeUpdate_Policy
        $Script:RegistryConfig.Edge_Policy
    )
    
    foreach ($key in $policyKeys) {
        if (Test-Path $key) {
            Write-Host "  ✓ " -ForegroundColor Yellow -NoNewline
            Write-Host "Stratégies détectées: " -NoNewline
            Write-Host "$key" -ForegroundColor Gray
            
            $props = Get-ItemProperty -Path $key -ErrorAction SilentlyContinue
            if ($props) {
                $propCount = ($props.PSObject.Properties | Where-Object { $_.Name -notlike "PS*" }).Count
                Write-Host "    → $propCount paramètres configurés" -ForegroundColor Gray
            }
        }
    }
    
    Write-Host ""
    Write-Host "🛡️  PROTECTION AVANCÉE :" -ForegroundColor Cyan
    Write-Host ("─" * 75)
    
    # Vérifier IFEO
    $ifeoBase = "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options"
    $ifeoConfigured = $false
    
    foreach ($exe in @("msedge.exe", "MicrosoftEdge.exe")) {
        $ifeoPath = Join-Path $ifeoBase $exe
        if (Test-Path $ifeoPath) {
            $debugger = Get-ItemProperty -Path $ifeoPath -Name "Debugger" -ErrorAction SilentlyContinue
            if ($debugger) {
                Write-Host "  ✓ IFEO configuré pour: $exe" -ForegroundColor Green
                $ifeoConfigured = $true
            }
        }
    }
    
    if (-not $ifeoConfigured) {
        Write-Host "  IFEO non configuré" -ForegroundColor Gray
    }
    
    # Vérifier Hosts
    $hostsContent = Get-Content $Script:Config.HostsFile -ErrorAction SilentlyContinue
    if ($hostsContent -match "Edge Manager Block") {
        Write-Host "  ✓ Fichier HOSTS configuré (blocage DNS)" -ForegroundColor Green
    } else {
        Write-Host "  Fichier HOSTS standard" -ForegroundColor Gray
    }
    
    Write-Host ""
    Write-Host ("═" * 75) -ForegroundColor Cyan
}

# ═══════════════════════════════════════════════════════════════
#                    ACTIONS PRINCIPALES
# ═══════════════════════════════════════════════════════════════

function Invoke-DisableEdge {
    Show-Header "DÉSACTIVATION COMPLÈTE DE MICROSOFT EDGE"
    
    Write-Log "Démarrage de la désactivation Edge (Méthodes: $Methods)" -Level INFO
    Write-Log "Version du script: $($Script:Config.Version)" -Level INFO
    
    # Arrêter tous les processus Edge
    Stop-AllEdgeProcesses
    
    # Appliquer les méthodes demandées
    switch ($Methods) {
        "All" {
            Disable-EdgeViaRegistry
            Disable-EdgeTasksAndServices
            Disable-EdgeAdvanced
            if ($Force) { Clear-EdgeUserData }
        }
        "Registry" {
            Disable-EdgeViaRegistry
        }
        "Tasks" {
            Disable-EdgeTasksAndServices
        }
        "Service" {
            Disable-EdgeTasksAndServices
        }
        "Advanced" {
            Disable-EdgeAdvanced
        }
    }
    
    # Marquer la désactivation
    $managerKey = $Script:RegistryConfig.EdgeManager
    if (-not (Test-Path $managerKey)) {
        New-Item -Path $managerKey -Force | Out-Null
    }
    
    Set-ItemProperty -Path $managerKey -Name "DisabledDate" -Value (Get-Date -Format "yyyy-MM-dd HH:mm:ss") -Type String -Force
    Set-ItemProperty -Path $managerKey -Name "DisabledBy" -Value $env:USERNAME -Type String -Force
    Set-ItemProperty -Path $managerKey -Name "Methods" -Value $Methods -Type String -Force
    Set-ItemProperty -Path $managerKey -Name "Version" -Value $Script:Config.Version -Type String -Force
    
    Write-Host ""
    Write-Log "✅ DÉSACTIVATION TERMINÉE AVEC SUCCÈS" -Level SUCCESS
    Write-Host ""
    Write-Host "💡 Recommandations :" -ForegroundColor Yellow
    Write-Host "   • Redémarrer le système pour appliquer tous les changements"
    Write-Host "   • Vérifier l'état avec: .\$($MyInvocation.MyCommand.Name) -Action Status"
    Write-Host "   • Sauvegardes disponibles dans: $($Script:Config.BackupPath)"
}

function Invoke-EnableEdge {
    Show-Header "RESTAURATION DE MICROSOFT EDGE"
    
    Write-Log "Démarrage de la restauration Edge..." -Level INFO
    
    # Restaurer selon les méthodes
    switch ($Methods) {
        "All" {
            Enable-EdgeViaRegistry
            Enable-EdgeTasksAndServices
            Enable-EdgeAdvanced
        }
        "Registry" {
            Enable-EdgeViaRegistry
        }
        "Tasks" {
            Enable-EdgeTasksAndServices
        }
        "Service" {
            Enable-EdgeTasksAndServices
        }
        "Advanced" {
            Enable-EdgeAdvanced
        }
    }
    
    # Supprimer le marqueur
    $managerKey = $Script:RegistryConfig.EdgeManager
    if (Test-Path $managerKey) {
        Remove-Item -Path $managerKey -Recurse -Force
    }
    
    Write-Host ""
    Write-Log "✅ RESTAURATION TERMINÉE" -Level SUCCESS
    Write-Host ""
    Write-Host "💡 Recommandations :" -ForegroundColor Yellow
    Write-Host "   • Redémarrer le système"
    Write-Host "   • Edge se réactivera automatiquement"
    Write-Host "   • Les mises à jour reprendront normalement"
}

# ═══════════════════════════════════════════════════════════════
#                        POINT D'ENTRÉE
# ═══════════════════════════════════════════════════════════════

# Vérifier les privilèges administrateur
if (-not (Test-AdminRights)) {
    if ($Action -ne "Status") {
        Start-ElevatedProcess
        exit
    }
}

# Afficher l'en-tête
Clear-Host
Write-Host ""
Write-Host ("═" * 75) -ForegroundColor Cyan
Write-Host "  EDGE MANAGER v$($Script:Config.Version) " -ForegroundColor Yellow
Write-Host "  Gestionnaire avancé Microsoft Edge by Helloptimizer.fr" -ForegroundColor Gray
Write-Host ("═" * 75) -ForegroundColor Cyan
Write-Host ""

# Exécuter l'action demandée
switch ($Action) {
    "Disable" {
        Invoke-DisableEdge
    }
    "Enable" {
        Invoke-EnableEdge
    }
    "Status" {
        Get-EdgeStatus
    }
}

Write-Host ""
Write-Host "Log disponible : $LogPath" -ForegroundColor Gray
Write-Host ""