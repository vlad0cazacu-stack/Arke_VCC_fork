<#
.SYNOPSIS
    Al doilea strat de protecție (VCC): firewall-ul Windows blochează orice conexiune de rețea a lui VFM (Arke modificat).

.DESCRIPTION
    Adaugă două reguli în Windows Defender Firewall, pentru programul dat (vfm.exe):
    blochează toate conexiunile ieșite și toate cele intrate, pe orice profil de rețea
    (domeniu, privată, publică). O regulă de blocare are prioritate față de orice regulă care permite.

    Acoperă tot ce rulează în procesele lui VFM, inclusiv bibliotecile și componentele Windows
    încărcate de el, și procesele ajutătoare, care sunt tot vfm.exe.

    Share-urile de rețea (\\server\folder) merg în continuare: conexiunea SMB o face Windows
    însuși (procesul System), nu vfm.exe.

    Limite:
    - Regula ține de calea fișierului: dacă muți sau redenumești vfm.exe, rulează scriptul din nou.
    - Pe un calculator de firmă, politicile IT (GPO) pot dezactiva regulile locale de firewall.

.PARAMETER ExePath
    Calea către vfm.exe.

.PARAMETER ExtraExe
    Alte programe de blocat la fel (opțional), de exemplu serviciul de indexare, dacă e instalat
    ca fișier separat.

.PARAMETER Remove
    Scoate regulile adăugate de acest script.

.EXAMPLE
    .\firewall-windows.ps1 -ExePath "C:\Tools\VFM\vfm.exe"

.EXAMPLE
    .\firewall-windows.ps1 -Remove
#>
#Requires -RunAsAdministrator
param(
    [string]$ExePath,
    [string[]]$ExtraExe = @(),
    [switch]$Remove
)

$ErrorActionPreference = "Stop"
$Group = "VFM - fara retea"
# Numele de dinainte de VFM (D-006): regulile vechi, pentru arke.exe, sunt scoase și ele.
$OldGroup = "Arke VCC - fara retea"

function Remove-ArkeRules {
    foreach ($g in @($Group, $OldGroup)) {
        Get-NetFirewallRule -Group $g -ErrorAction SilentlyContinue | Remove-NetFirewallRule
    }
}

if ($Remove) {
    Remove-ArkeRules
    Write-Host "Regulile '$Group' au fost scoase."
    return
}

if (-not $ExePath) {
    throw "Dă calea către vfm.exe, de exemplu: .\firewall-windows.ps1 -ExePath 'C:\Tools\VFM\vfm.exe'"
}

$programs = @($ExePath) + $ExtraExe | ForEach-Object { (Resolve-Path -LiteralPath $_).Path }

# Pornim de la zero, ca rularea repetată să nu dubleze regulile.
Remove-ArkeRules

foreach ($program in $programs) {
    $name = Split-Path -Leaf $program
    foreach ($direction in "Outbound", "Inbound") {
        New-NetFirewallRule `
            -DisplayName "$Group - $name ($direction)" `
            -Group $Group `
            -Program $program `
            -Direction $direction `
            -Action Block `
            -Profile Any `
            -Enabled True | Out-Null
    }
}

# Firewall-ul trebuie să fie pornit pentru ca regulile să conteze.
$off = Get-NetFirewallProfile | Where-Object { -not $_.Enabled }
if ($off) {
    Write-Warning ("Firewall-ul e oprit pe profilul: " + (($off | ForEach-Object Name) -join ", ") + ". Regulile nu au efect acolo.")
}

Get-NetFirewallRule -Group $Group |
    Select-Object DisplayName, Direction, Action, Enabled |
    Format-Table -AutoSize
Write-Host "Gata. Pentru a le scoate: .\firewall-windows.ps1 -Remove"
