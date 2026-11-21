# Cartridge Shelf - tiny local backend.
# Serves the UI on http://localhost:<port>/ (localhost only), reads the Steam library,
# fetches covers from SteamGridDB, and launches games.
param(
    [switch]$NoBrowser,   # start the server only (for development)
    [int]$Port = 47823
)

$ErrorActionPreference = 'Stop'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
Add-Type -AssemblyName System.Windows.Forms, System.Drawing

$Root       = Split-Path -Parent $PSScriptRoot
$AppDir     = Join-Path $Root 'app'
$DataDir    = Join-Path $Root 'data'
$CoverDir   = Join-Path $DataDir 'covers'
$LibFile    = Join-Path $DataDir 'library.json'
$CfgFile    = Join-Path $DataDir 'config.json'
$LogFile    = Join-Path $DataDir 'server.log'
$ProfileDir = Join-Path $DataDir 'browser-profile'
New-Item -ItemType Directory -Force $CoverDir | Out-Null
$Utf8  = New-Object System.Text.UTF8Encoding $false
$Token = [guid]::NewGuid().ToString('N')

function Write-Log($msg) {
    try { [IO.File]::AppendAllText($LogFile, "$(Get-Date -Format s)  $msg`r`n", $Utf8) } catch {}
}

# ---------------------------------------------------------------- JSON helpers
function ConvertTo-Hash($o) {
    if ($null -eq $o) { return $null }
    if ($o -is [System.Management.Automation.PSCustomObject]) {
        $h = [ordered]@{}
        foreach ($p in $o.PSObject.Properties) { $h[$p.Name] = ConvertTo-Hash $p.Value }
        return $h
    }
    if ($o -is [array]) {
        $list = New-Object System.Collections.ArrayList
        foreach ($i in $o) { [void]$list.Add((ConvertTo-Hash $i)) }
        return , $list
    }
    return $o
}

function Read-JsonFile($path) {
    if (-not (Test-Path $path)) { return $null }
    $txt = [IO.File]::ReadAllText($path, $Utf8)
    if (-not $txt.Trim()) { return $null }
    return ConvertTo-Hash ($txt | ConvertFrom-Json)
}

function Write-JsonFile($path, $obj) {
    [IO.File]::WriteAllText($path, (ConvertTo-Json -InputObject $obj -Depth 10), $Utf8)
}

# ---------------------------------------------------------------- config + library
function Get-Config {
    $cfg = Read-JsonFile $CfgFile
    if (-not $cfg) {
        $cfg = [ordered]@{ steamGridDbApiKey = ''; fullscreen = $true; browser = '' }
        Write-JsonFile $CfgFile $cfg
    }
    if (-not $cfg.Contains('romFolders') -or $null -eq $cfg.romFolders) { $cfg.romFolders = New-Object System.Collections.ArrayList }
    elseif ($cfg.romFolders -isnot [System.Collections.ArrayList]) {
        $l = New-Object System.Collections.ArrayList; foreach ($x in @($cfg.romFolders)) { [void]$l.Add($x) }; $cfg.romFolders = $l
    }
    return $cfg
}

function Get-SgdbKey {
    $k = (Get-Config).steamGridDbApiKey
    if (-not $k) { $k = $env:STEAMGRIDDB_API_KEY }
    if ($k) { return $k.Trim() }
    return $null
}

$script:FirstRun = -not (Test-Path $LibFile)
$script:Lib = Read-JsonFile $LibFile
if (-not $script:Lib) { $script:Lib = [ordered]@{} }
if (-not $script:Lib.Contains('settings') -or -not $script:Lib.settings) { $script:Lib.settings = [ordered]@{ sort = 'az'; sound = $true } }
foreach ($k in 'games', 'hiddenSteam', 'hiddenRoms') {
    if (-not $script:Lib.Contains($k) -or $null -eq $script:Lib[$k]) { $script:Lib[$k] = New-Object System.Collections.ArrayList }
    elseif ($script:Lib[$k] -isnot [System.Collections.ArrayList]) {
        $l = New-Object System.Collections.ArrayList; foreach ($x in @($script:Lib[$k])) { [void]$l.Add($x) }; $script:Lib[$k] = $l
    }
}
$script:SgdbCache = @{}

function Save-Library { Write-JsonFile $LibFile $script:Lib }
function New-Id { [guid]::NewGuid().ToString('N').Substring(0, 10) }
function Find-Game($id) { foreach ($g in $script:Lib.games) { if ($g.id -eq $id) { return $g } }; throw "Game not found" }

function New-Game($name, $type) {
    return [ordered]@{
        id = New-Id; name = $name; type = $type; appId = $null; path = $null
        cover = $null; hero = $null; icon = $null; color = $null; sgdbId = $null; sgdbIndex = 0
        added = (Get-Date).ToString('o'); lastPlayed = $null; plays = 0
    }
}

# ---------------------------------------------------------------- art files
function Set-ArtFile($g, $kind, $srcPath, $url) {
    # copies a local file or downloads a URL into data/covers and points the game at it
    $from = if ($url) { $url } else { $srcPath }
    $ext = [IO.Path]::GetExtension(($from -split '\?')[0]).ToLower()
    if ($ext -notin '.jpg', '.jpeg', '.png', '.webp', '.gif') { $ext = '.jpg' }
    $name = "$($g.id)-$kind-$([DateTime]::Now.Ticks)$ext"
    $dest = Join-Path $CoverDir $name
    if ($url) { Invoke-WebRequest -Uri $url -OutFile $dest -UseBasicParsing -TimeoutSec 30 }
    else { Copy-Item -LiteralPath $srcPath -Destination $dest }
    $old = $g[$kind]
    if ($old) { Remove-Item -LiteralPath (Join-Path $CoverDir $old) -ErrorAction SilentlyContinue }
    $g[$kind] = $name
}

function Save-Icon($g, $path) {
    try {
        $target = $path
        if ($path -like '*.lnk') {
            $t = (New-Object -ComObject WScript.Shell).CreateShortcut($path).TargetPath
            if ($t -and (Test-Path -LiteralPath $t)) { $target = $t }
        }
        $ico = [System.Drawing.Icon]::ExtractAssociatedIcon($target)
        if ($ico) {
            $name = "$($g.id)-icon.png"
            $bmp = $ico.ToBitmap()
            $bmp.Save((Join-Path $CoverDir $name), [System.Drawing.Imaging.ImageFormat]::Png)
            $bmp.Dispose(); $ico.Dispose()
            $g.icon = $name
        }
    } catch { Write-Log "icon failed for ${path}: $_" }
}

# ---------------------------------------------------------------- Steam
function Get-SteamPath {
    try { return ((Get-ItemProperty 'HKCU:\Software\Valve\Steam' -ErrorAction Stop).SteamPath -replace '/', '\') } catch { return $null }
}

$SteamSkip = '^(Proton |Steam Linux Runtime|Steamworks Common|SteamVR)|Redistributable|Dedicated Server|Soundtrack|^Wallpaper Engine$'

function Get-SteamGames {
    $steam = Get-SteamPath
    if (-not $steam -or -not (Test-Path $steam)) { return @() }
    $libs = New-Object System.Collections.ArrayList
    [void]$libs.Add($steam)
    $vdf = Join-Path $steam 'steamapps\libraryfolders.vdf'
    if (Test-Path $vdf) {
        foreach ($m in [regex]::Matches([IO.File]::ReadAllText($vdf, $Utf8), '"path"\s+"([^"]+)"')) {
            $p = $m.Groups[1].Value -replace '\\\\', '\'
            if ($libs -notcontains $p) { [void]$libs.Add($p) }
        }
    }
    $found = @()
    foreach ($lib in $libs) {
        foreach ($f in Get-ChildItem (Join-Path $lib 'steamapps') -Filter 'appmanifest_*.acf' -ErrorAction SilentlyContinue) {
            $t = [IO.File]::ReadAllText($f.FullName, $Utf8)
            $id = [regex]::Match($t, '"appid"\s+"(\d+)"').Groups[1].Value
            $name = [regex]::Match($t, '"name"\s+"([^"]+)"').Groups[1].Value
            if (-not $id -or -not $name) { continue }
            if ($id -eq '228980' -or $name -match $SteamSkip) { continue }
            $found += [ordered]@{ appId = $id; name = $name }
        }
    }
    return $found
}

function Find-SteamArt($appId, [string[]]$names) {
    $steam = Get-SteamPath
    if (-not $steam) { return $null }
    $cache = Join-Path $steam 'appcache\librarycache'
    $dir = Join-Path $cache $appId
    foreach ($n in $names) {
        if (Test-Path $dir) {
            $f = Get-ChildItem $dir -Recurse -File -Filter $n -ErrorAction SilentlyContinue | Select-Object -First 1
            if ($f) { return $f.FullName }
        }
        $old = Join-Path $cache "${appId}_$n"
        if (Test-Path $old) { return $old }
    }
    return $null
}

# ---------------------------------------------------------------- SteamGridDB
function Invoke-Sgdb($path) {
    $key = Get-SgdbKey
    if (-not $key) { throw 'SteamGridDB API key is not set' }
    return Invoke-RestMethod -Uri "https://www.steamgriddb.com/api/v2$path" -Headers @{ Authorization = "Bearer $key" } -TimeoutSec 20
}

function Get-SgdbGameId($g) {
    if ($g.sgdbId) { return $g.sgdbId }
    if ($g.type -eq 'steam' -and $g.appId) {
        try { $r = Invoke-Sgdb "/games/steam/$($g.appId)"; if ($r.success -and $r.data.id) { $g.sgdbId = $r.data.id; return $g.sgdbId } } catch {}
    }
    $r = Invoke-Sgdb "/search/autocomplete/$([uri]::EscapeDataString($g.name))"
    $hits = @($r.data)
    if ($r.success -and $hits.Count -gt 0) { $g.sgdbId = $hits[0].id; return $g.sgdbId }
    return $null
}

function Get-SgdbUrls($g, $kind) {
    # kind: grids (portrait covers) | heroes (wide backgrounds)
    $cacheKey = "$($g.id)|$kind"
    if ($script:SgdbCache.ContainsKey($cacheKey)) { return $script:SgdbCache[$cacheKey] }
    $gid = Get-SgdbGameId $g
    if (-not $gid) { return @() }
    $q = if ($kind -eq 'grids') { '?dimensions=600x900,342x482,660x930&types=static' } else { '?types=static' }
    $r = Invoke-Sgdb "/$kind/game/$gid$q"
    $urls = @()
    if ($r.success) { $urls = @($r.data | ForEach-Object { $_.url }) }
    $script:SgdbCache[$cacheKey] = $urls
    return $urls
}

function Set-SgdbArt($g, $kind, $field, $index) {
    $urls = @(Get-SgdbUrls $g $kind)
    if ($urls.Count -eq 0) { return 0 }
    $i = [Math]::Abs([int]$index) % $urls.Count
    Set-ArtFile $g $field $null $urls[$i]
    return $urls.Count
}

function Complete-Art($g, [switch]$PreferOnline) {
    # fills in cover + hero for a game: Steam cache first, SteamGridDB for anything missing
    $hasKey = [bool](Get-SgdbKey)
    if ($hasKey -and ($PreferOnline -or -not $g.cover)) {
        try { [void](Set-SgdbArt $g 'grids' 'cover' 0); $g.sgdbIndex = 0 } catch { Write-Log "sgdb grid failed for $($g.name): $_" }
    }
    if ($g.type -eq 'steam') {
        if (-not $g.cover) { $p = Find-SteamArt $g.appId 'library_600x900_2x.jpg', 'library_600x900.jpg', 'library_capsule.jpg'; if ($p) { Set-ArtFile $g 'cover' $p } }
        if (-not $g.hero)  { $p = Find-SteamArt $g.appId 'library_hero.jpg', 'header.jpg', 'library_header.jpg'; if ($p) { Set-ArtFile $g 'hero' $p } }
    }
    if ($hasKey -and -not $g.hero) {
        try { [void](Set-SgdbArt $g 'heroes' 'hero' 0) } catch { Write-Log "sgdb hero failed for $($g.name): $_" }
    }
}

function Import-Steam {
    $found = @(Get-SteamGames)
    $added = 0
    foreach ($s in $found) {
        if ($script:Lib.hiddenSteam -contains $s.appId) { continue }
        $existing = $null
        foreach ($g in $script:Lib.games) { if ($g.type -eq 'steam' -and "$($g.appId)" -eq $s.appId) { $existing = $g; break } }
        if ($existing) { if (-not $existing.cover -or -not $existing.hero) { Complete-Art $existing }; continue }
        $g = New-Game $s.name 'steam'
        $g.appId = $s.appId
        Complete-Art $g
        [void]$script:Lib.games.Add($g)
        $added++
    }
    # drop Steam games that were uninstalled
    $ids = @($found | ForEach-Object { $_.appId })
    $gone = @($script:Lib.games | Where-Object { $_.type -eq 'steam' -and $ids -notcontains "$($_.appId)" })
    foreach ($g in $gone) { $script:Lib.games.Remove($g) }
    Save-Library
    return @{ added = $added; removed = $gone.Count; found = $found.Count }
}

# ---------------------------------------------------------------- ROMs
# Which console a file belongs to: by extension, or (for .zip/.7z/.bin) by a parent folder name.
$RomSystems = [ordered]@{
    nes  = @{ ext = '.nes', '.fds', '.unf', '.unif'; folders = 'nes', 'famicom', 'nintendo entertainment system'; thumbs = 'Nintendo - Nintendo Entertainment System' }
    snes = @{ ext = '.sfc', '.smc', '.fig', '.swc'; folders = 'snes', 'sfc', 'super nintendo', 'super famicom', 'super nintendo entertainment system'; thumbs = 'Nintendo - Super Nintendo Entertainment System' }
    gb   = @{ ext = '.gb'; folders = 'gb', 'game boy', 'gameboy'; thumbs = 'Nintendo - Game Boy' }
    gbc  = @{ ext = '.gbc'; folders = 'gbc', 'game boy color', 'gameboy color'; thumbs = 'Nintendo - Game Boy Color' }
    gba  = @{ ext = '.gba'; folders = 'gba', 'game boy advance', 'gameboy advance'; thumbs = 'Nintendo - Game Boy Advance' }
    md   = @{ ext = '.md', '.gen', '.smd', '.68k'; folders = 'md', 'genesis', 'megadrive', 'mega drive', 'sega genesis', 'sega mega drive'; thumbs = 'Sega - Mega Drive - Genesis' }
    n64  = @{ ext = '.n64', '.z64', '.v64'; folders = 'n64', 'nintendo 64'; thumbs = 'Nintendo - Nintendo 64' }
}

function Get-RomSystem($file) {
    $ext = $file.Extension.ToLower()
    foreach ($k in $RomSystems.Keys) { if ($RomSystems[$k].ext -contains $ext) { return $k } }
    if ($ext -in '.zip', '.7z', '.bin') {
        $d = $file.Directory
        while ($d) {
            $n = $d.Name.ToLower()
            foreach ($k in $RomSystems.Keys) { if ($RomSystems[$k].folders -contains $n) { return $k } }
            $d = $d.Parent
        }
    }
    return $null
}

function Get-CleanRomName($base) {
    $n = ($base -replace '\s*[\(\[][^\)\]]*[\)\]]', '').Trim()
    if ($n -match '^(.*), (The|A|An)$') { $n = "$($Matches[2]) $($Matches[1])" }
    if (-not $n) { $n = $base }
    return $n
}

function Import-Roms {
    $cfg = Get-Config
    $added = 0
    $known = @{}
    foreach ($g in $script:Lib.games) { if ($g.type -eq 'rom') { $known[$g.path.ToLower()] = $true } }
    foreach ($folder in $cfg.romFolders) {
        if (-not (Test-Path -LiteralPath $folder)) { continue }
        foreach ($f in Get-ChildItem -LiteralPath $folder -Recurse -File -ErrorAction SilentlyContinue) {
            if ($f.Length -gt 256MB -or $known.ContainsKey($f.FullName.ToLower())) { continue }
            if ($script:Lib.hiddenRoms -contains $f.FullName) { continue }
            $sys = Get-RomSystem $f
            if (-not $sys) { continue }
            $base = [IO.Path]::GetFileNameWithoutExtension($f.Name)
            $g = New-Game (Get-CleanRomName $base) 'rom'
            $g.system = $sys
            $g.path = $f.FullName
            $g.romName = $base
            $g.artTried = $false
            $g.color = $null
            [void]$script:Lib.games.Add($g)
            $known[$f.FullName.ToLower()] = $true
            $added++
        }
    }
    # forget ROMs that were deleted or whose folder was removed from the list
    $gone = @($script:Lib.games | Where-Object {
            if ($_.type -ne 'rom') { return $false }
            $p = $_.path
            if (-not (Test-Path -LiteralPath $p)) { return $true }
            -not ($cfg.romFolders | Where-Object { $p.StartsWith($_.TrimEnd('\') + '\', [StringComparison]::OrdinalIgnoreCase) })
        })
    foreach ($g in $gone) { $script:Lib.games.Remove($g) }
    Save-Library
    return @{ added = $added; removed = $gone.Count }
}

function Complete-RomArt($g) {
    # box art + title screen from the libretro thumbnail archive (matches No-Intro file names),
    # then SteamGridDB as a fallback for the cover
    $g.artTried = $true
    $sysName = [uri]::EscapeDataString($RomSystems[$g.system].thumbs)
    $file = [uri]::EscapeDataString(($g.romName -replace '[&\*/:`<>\?\\\|"]', '_')) + '.png'
    if (-not $g.cover) {
        try { Set-ArtFile $g 'cover' $null "https://thumbnails.libretro.com/$sysName/Named_Boxarts/$file" } catch {}
    }
    if (-not $g.hero) {
        try { Set-ArtFile $g 'hero' $null "https://thumbnails.libretro.com/$sysName/Named_Titles/$file" } catch {}
    }
    if (-not $g.cover -and (Get-SgdbKey)) {
        try { [void](Set-SgdbArt $g 'grids' 'cover' 0) } catch {}
    }
    Save-Library
}

function Show-FolderDialog($desc) {
    $owner = New-Object System.Windows.Forms.Form
    $owner.TopMost = $true; $owner.ShowInTaskbar = $false; $owner.Opacity = 0
    $owner.FormBorderStyle = 'None'; $owner.StartPosition = 'CenterScreen'; $owner.Size = New-Object System.Drawing.Size 1, 1
    $owner.Show(); $owner.Activate()
    $dlg = New-Object System.Windows.Forms.FolderBrowserDialog
    $dlg.Description = $desc
    $dlg.ShowNewFolderButton = $false
    try { $res = $dlg.ShowDialog($owner) } finally { $owner.Close(); $owner.Dispose() }
    if ($res -eq [System.Windows.Forms.DialogResult]::OK) { return $dlg.SelectedPath }
    return $null
}

# ---------------------------------------------------------------- dialogs
function Show-OpenDialog($title, $filter) {
    $owner = New-Object System.Windows.Forms.Form
    $owner.TopMost = $true; $owner.ShowInTaskbar = $false; $owner.Opacity = 0
    $owner.FormBorderStyle = 'None'; $owner.StartPosition = 'CenterScreen'; $owner.Size = New-Object System.Drawing.Size 1, 1
    $owner.Show(); $owner.Activate()
    $dlg = New-Object System.Windows.Forms.OpenFileDialog
    $dlg.Title = $title; $dlg.Filter = $filter
    try { $res = $dlg.ShowDialog($owner) } finally { $owner.Close(); $owner.Dispose() }
    if ($res -eq [System.Windows.Forms.DialogResult]::OK) { return $dlg.FileName }
    return $null
}

function Get-NiceName($path) {
    $base = [IO.Path]::GetFileNameWithoutExtension($path)
    if ($path -like '*.exe') {
        try {
            $pn = (Get-Item -LiteralPath $path).VersionInfo.ProductName
            if ($pn -and $pn.Trim() -and $pn -notmatch '^(Unity|Unreal|UnrealGame|Launcher|Game)$') { return $pn.Trim() }
        } catch {}
    }
    return (($base -replace '[_\.]+', ' ') -replace '\s+', ' ').Trim()
}

# ---------------------------------------------------------------- browser
function Get-BrowserExe {
    $cfg = Get-Config
    if ($cfg.browser -and (Test-Path $cfg.browser)) { return $cfg.browser }
    foreach ($app in 'msedge.exe', 'chrome.exe') {
        try {
            $p = (Get-ItemProperty "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\$app" -ErrorAction Stop).'(default)'
            if ($p -and (Test-Path $p)) { return $p }
        } catch {}
    }
    throw 'Could not find Microsoft Edge or Google Chrome.'
}

function Get-BrowserProcesses {
    $exeName = [IO.Path]::GetFileName($script:BrowserExe)
    return @(Get-CimInstance Win32_Process -Filter "Name='$exeName'" -ErrorAction SilentlyContinue |
        Where-Object { $_.CommandLine -and $_.CommandLine.Contains($ProfileDir) })
}

function Start-Browser {
    $script:BrowserExe = Get-BrowserExe
    $a = @(
        "--user-data-dir=`"$ProfileDir`"", "--app=http://localhost:$Port/",
        '--no-first-run', '--no-default-browser-check', '--autoplay-policy=no-user-gesture-required',
        '--disable-features=Translate', '--hide-crash-restore-bubble', '--window-size=1600,900'
    )
    if ((Get-Config).fullscreen) { $a += '--start-fullscreen' }
    Start-Process -FilePath $script:BrowserExe -ArgumentList $a | Out-Null
}

# ---------------------------------------------------------------- API
function Get-State {
    return @{ library = $script:Lib; sgdb = [bool](Get-SgdbKey); firstRun = $script:FirstRun; romFolders = @((Get-Config).romFolders) }
}

function Invoke-Api($name, $body) {
    switch ($name) {
        'library' { return Get-State }

        'import-steam' {
            $r = Import-Steam
            $script:FirstRun = $false
            $s = Get-State; $s.result = $r; return $s
        }

        'add-game' {
            $path = Show-OpenDialog 'Pick a game (.exe, shortcut or .url)' 'Games and shortcuts|*.exe;*.lnk;*.url;*.bat|All files|*.*'
            if (-not $path) { $s = Get-State; $s.cancelled = $true; return $s }
            $g = New-Game (Get-NiceName $path) 'exe'
            $g.path = $path
            Save-Icon $g $path
            try { Complete-Art $g } catch {}
            [void]$script:Lib.games.Add($g)
            Save-Library
            $s = Get-State; $s.gameId = $g.id; return $s
        }

        'set-cover' {
            $g = Find-Game $body.id
            $path = Show-OpenDialog "Pick a cover for $($g.name)" 'Images|*.jpg;*.jpeg;*.png;*.webp;*.gif'
            if (-not $path) { $s = Get-State; $s.cancelled = $true; return $s }
            Set-ArtFile $g 'cover' $path
            Save-Library
            return Get-State
        }

        'online-cover' {
            $g = Find-Game $body.id
            $next = [int]$g.sgdbIndex + 1
            if (-not $g.cover) { $next = 0 }
            $count = Set-SgdbArt $g 'grids' 'cover' $next
            if ($count -eq 0) { throw "SteamGridDB has no covers for '$($g.name)'. Try renaming it." }
            $g.sgdbIndex = $next % $count
            Save-Library
            $s = Get-State; $s.message = "Cover $($g.sgdbIndex + 1) of $count"; return $s
        }

        'online-hero' {
            $g = Find-Game $body.id
            $next = [int]$g.sgdbHeroIndex + 1
            $count = Set-SgdbArt $g 'heroes' 'hero' $next
            if ($count -eq 0) { throw "SteamGridDB has no backgrounds for '$($g.name)'." }
            $g.sgdbHeroIndex = $next % $count
            Save-Library
            $s = Get-State; $s.message = "Background $($g.sgdbHeroIndex + 1) of $count"; return $s
        }

        'refresh-covers' {
            if (-not (Get-SgdbKey)) { throw 'Set your SteamGridDB API key first.' }
            $n = 0
            foreach ($g in $script:Lib.games) {
                try { $g.sgdbIndex = 0; if ((Set-SgdbArt $g 'grids' 'cover' 0) -gt 0) { $n++ } } catch { Write-Log "refresh failed for $($g.name): $_" }
            }
            Save-Library
            $s = Get-State; $s.message = "Updated $n covers"; return $s
        }

        'update' {
            $g = Find-Game $body.id
            if ($body.Contains('name') -and "$($body.name)".Trim()) {
                $g.name = "$($body.name)".Trim()
                $g.sgdbId = $null   # name changed: search SteamGridDB again next time
                foreach ($k in @($script:SgdbCache.Keys)) { if ($k.StartsWith("$($g.id)|")) { $script:SgdbCache.Remove($k) } }
            }
            if ($body.Contains('color')) { $g.color = $body.color }
            Save-Library
            return Get-State
        }

        'remove' {
            $g = Find-Game $body.id
            if ($g.type -eq 'steam' -and $script:Lib.hiddenSteam -notcontains "$($g.appId)") { [void]$script:Lib.hiddenSteam.Add("$($g.appId)") }
            if ($g.type -eq 'rom' -and $script:Lib.hiddenRoms -notcontains $g.path) { [void]$script:Lib.hiddenRoms.Add($g.path) }
            foreach ($k in 'cover', 'hero', 'icon') { if ($g[$k]) { Remove-Item -LiteralPath (Join-Path $CoverDir $g[$k]) -ErrorAction SilentlyContinue } }
            $script:Lib.games.Remove($g)
            Save-Library
            return Get-State
        }

        'add-rom-folder' {
            $path = Show-FolderDialog 'Pick the folder with your ROMs (subfolders are scanned too)'
            if (-not $path) { $s = Get-State; $s.cancelled = $true; return $s }
            $cfg = Get-Config
            if (-not ($cfg.romFolders | Where-Object { $_ -eq $path })) { [void]$cfg.romFolders.Add($path); Write-JsonFile $CfgFile $cfg }
            $r = Import-Roms
            $s = Get-State; $s.result = $r; return $s
        }

        'remove-rom-folder' {
            $cfg = Get-Config
            $keep = New-Object System.Collections.ArrayList
            foreach ($f in $cfg.romFolders) { if ($f -ne $body.path) { [void]$keep.Add($f) } }
            $cfg.romFolders = $keep
            Write-JsonFile $CfgFile $cfg
            $r = Import-Roms
            $s = Get-State; $s.result = $r; return $s
        }

        'scan-roms' {
            $r = Import-Roms
            $s = Get-State; $s.result = $r; return $s
        }

        'rom-art' {
            # returns only the one game so the shelf can update a single cartridge
            $g = Find-Game $body.id
            if ($g.type -eq 'rom') { Complete-RomArt $g }
            return @{ game = $g }
        }

        'launch' {
            $g = Find-Game $body.id
            if ($g.type -eq 'rom') {
                # ROMs run in the built-in emulator; the backend only records the play
            } elseif ($g.type -eq 'steam') {
                Start-Process "steam://rungameid/$($g.appId)"
            } else {
                if (-not (Test-Path -LiteralPath $g.path)) { throw "Can't find $($g.path)" }
                if ($g.path -like '*.exe') { Start-Process -FilePath $g.path -WorkingDirectory (Split-Path -Parent $g.path) }
                else { Start-Process -FilePath $g.path }
            }
            $g.lastPlayed = (Get-Date).ToString('o')
            $g.plays = [int]$g.plays + 1
            Save-Library
            return Get-State
        }

        'settings' {
            foreach ($k in 'sort', 'sound', 'filter') { if ($body.Contains($k)) { $script:Lib.settings[$k] = $body[$k] } }
            Save-Library
            return Get-State
        }

        'set-key' {
            $cfg = Get-Config
            $cfg.steamGridDbApiKey = "$($body.key)".Trim()
            Write-JsonFile $CfgFile $cfg
            $script:SgdbCache = @{}
            if ($cfg.steamGridDbApiKey) {
                try { [void](Invoke-Sgdb '/search/autocomplete/portal') } catch { throw "SteamGridDB rejected that key ($($_.Exception.Message))" }
            }
            return Get-State
        }

        'quit' { $script:Quit = $true; return @{ ok = $true } }
        'ping' { return @{ ok = $true } }
        default { throw "Unknown action: $name" }
    }
}

# ---------------------------------------------------------------- HTTP
$Mime = @{
    '.html' = 'text/html; charset=utf-8'; '.css' = 'text/css; charset=utf-8'; '.js' = 'application/javascript; charset=utf-8'
    '.json' = 'application/json'; '.png' = 'image/png'; '.jpg' = 'image/jpeg'; '.jpeg' = 'image/jpeg'
    '.webp' = 'image/webp'; '.gif' = 'image/gif'; '.svg' = 'image/svg+xml'; '.ico' = 'image/x-icon'; '.wasm' = 'application/wasm'; '.woff2' = 'font/woff2'
}

function Send-Bytes($ctx, [byte[]]$bytes, $type, $status = 200, $cache = 'no-cache') {
    try {
        $res = $ctx.Response
        $res.StatusCode = $status
        $res.ContentType = $type
        $res.Headers['Cache-Control'] = $cache
        $res.Headers['X-Content-Type-Options'] = 'nosniff'
        $res.ContentLength64 = $bytes.Length
        if ($ctx.Request.HttpMethod -eq 'HEAD') { $res.Close(); return }
        $res.OutputStream.Write($bytes, 0, $bytes.Length)
        $res.OutputStream.Close()
    } catch { try { $ctx.Response.Abort() } catch {} }
}

function Send-Json($ctx, $obj, $status = 200) {
    Send-Bytes $ctx $Utf8.GetBytes((ConvertTo-Json -InputObject $obj -Depth 10 -Compress)) 'application/json; charset=utf-8' $status
}

function Send-File($ctx, $baseDir, $relPath, $cache) {
    $base = [IO.Path]::GetFullPath($baseDir).TrimEnd('\')
    $full = [IO.Path]::GetFullPath((Join-Path $base $relPath))
    if (-not $full.StartsWith($base + '\', [StringComparison]::OrdinalIgnoreCase) -or -not (Test-Path -LiteralPath $full -PathType Leaf)) {
        Send-Bytes $ctx $Utf8.GetBytes('not found') 'text/plain' 404; return
    }
    $type = $Mime[[IO.Path]::GetExtension($full).ToLower()]
    if (-not $type) { $type = 'application/octet-stream' }
    Send-Bytes $ctx ([IO.File]::ReadAllBytes($full)) $type 200 $cache
}

function Invoke-Request($ctx) {
    $req = $ctx.Request
    if ($req.Headers['Host'] -ne "localhost:$Port") { Send-Bytes $ctx $Utf8.GetBytes('forbidden') 'text/plain' 403; return }
    $path = [Uri]::UnescapeDataString($req.Url.AbsolutePath)

    if ($path.StartsWith('/api/')) {
        if ($req.HttpMethod -ne 'POST' -or $req.Headers['X-Launcher-Token'] -ne $Token) { Send-Json $ctx @{ error = 'forbidden' } 403; return }
        $body = [ordered]@{}
        if ($req.HasEntityBody) {
            $txt = (New-Object IO.StreamReader($req.InputStream, $Utf8)).ReadToEnd()
            if ($txt.Trim()) { $body = ConvertTo-Hash ($txt | ConvertFrom-Json) }
        }
        $name = $path.Substring(5)
        try { Send-Json $ctx (Invoke-Api $name $body) }
        catch { Write-Log "api $name failed: $_"; Send-Json $ctx @{ error = $_.Exception.Message } 400 }
        return
    }

    if ($path -eq '/' -or $path -eq '/index.html') {
        $html = [IO.File]::ReadAllText((Join-Path $AppDir 'index.html'), $Utf8).Replace('__TOKEN__', $Token)
        Send-Bytes $ctx $Utf8.GetBytes($html) 'text/html; charset=utf-8'
    } elseif ($path.StartsWith('/rom/')) {
        # /rom/<token>/<gameId>/<file name>  - only files that are on the shelf can be read
        $parts = $path.Substring(5).Split('/')
        $g = $null
        if ($parts.Count -ge 2 -and $parts[0] -eq $Token) { foreach ($x in $script:Lib.games) { if ($x.id -eq $parts[1] -and $x.type -eq 'rom') { $g = $x } } }
        if (-not $g -or -not (Test-Path -LiteralPath $g.path)) { Send-Bytes $ctx $Utf8.GetBytes('not found') 'text/plain' 404; return }
        Send-Bytes $ctx ([IO.File]::ReadAllBytes($g.path)) 'application/octet-stream' 200 'no-store'
    } elseif ($path.StartsWith('/covers/')) {
        Send-File $ctx $CoverDir $path.Substring(8) 'max-age=31536000, immutable'
    } else {
        Send-File $ctx $AppDir $path.TrimStart('/') 'no-cache'
    }
}

# ---------------------------------------------------------------- main loop
$listener = $null
for ($try = 0; $try -lt 20; $try++) {
    $listener = New-Object System.Net.HttpListener
    $listener.Prefixes.Add("http://localhost:$Port/")
    try { $listener.Start(); break } catch { $listener = $null; $Port++ }
}
if (-not $listener) { Write-Log 'Could not open a local port.'; exit 1 }
Write-Log "Listening on http://localhost:$Port/"
Write-Host "Cartridge Shelf running on http://localhost:$Port/"

$script:Quit = $false
if (-not $NoBrowser) { Start-Browser }
$started = Get-Date
$lastCheck = Get-Date

try {
    while (-not $script:Quit) {
        $task = $listener.GetContextAsync()
        while (-not $task.Wait(500)) {
            # when the launcher window is closed, shut the backend down too
            if (-not $NoBrowser -and ((Get-Date) - $started).TotalSeconds -gt 15 -and ((Get-Date) - $lastCheck).TotalSeconds -gt 3) {
                $lastCheck = Get-Date
                if ((Get-BrowserProcesses).Count -eq 0) { $script:Quit = $true; break }
            }
        }
        if ($script:Quit) { break }
        try { Invoke-Request $task.Result } catch { Write-Log "request failed: $_" }
    }
} finally {
    if (-not $NoBrowser -and $script:BrowserExe) {
        Start-Sleep -Milliseconds 600
        foreach ($p in Get-BrowserProcesses) { Stop-Process -Id $p.ProcessId -Force -ErrorAction SilentlyContinue }
    }
    $listener.Stop()
    Write-Log 'Stopped.'
}
