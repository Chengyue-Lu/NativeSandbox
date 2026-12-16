param(
    [ValidatePattern('^[A-Za-z0-9][A-Za-z0-9-]*$')]
    [string]$BuildName,
    [switch]$RuntimeLab,
    [Alias('StoneAgeDemo')]
    [switch]$Playtest
)

$ErrorActionPreference = 'Stop'
if ($RuntimeLab -and $Playtest) {
    throw 'Choose one package mode.'
}
if (-not $BuildName) {
    $BuildName = if ($RuntimeLab) {
        'NativeSandbox-RuntimeLab-win-x64'
    } elseif ($Playtest) {
        'NativeSandbox-Playtest-win-x64'
    } else {
        'NativeSandbox-P2-win-x64'
    }
}
$launch = if ($RuntimeLab) {
    '"%~dp0engine-client.exe" --runtime-lab %*'
} elseif ($Playtest) {
    '"%~dp0engine-client.exe"'
} else {
    'if "%~1"=="" ("%~dp0engine-client.exe" --developer-menu) else ("%~dp0engine-client.exe" %*)'
}
$workspace = Split-Path -Parent $PSScriptRoot
$assetRoot = Join-Path (Split-Path -Parent $workspace) 'MC_Pixel_Studio/assets'
if (-not (Test-Path -LiteralPath (Join-Path $assetRoot 'runtime/default.zip') -PathType Leaf)) {
    throw "Missing the shared MC Pixel Studio visual bundle at $assetRoot"
}
$engineAssets = Join-Path $assetRoot 'engine'
$architecture = 'x86_64-pc-windows-msvc'
$staging = Join-Path $workspace ('target\package-' + [guid]::NewGuid().ToString('N'))
$package = Join-Path $staging $BuildName
$destination = Join-Path $workspace 'dist'
$notices = Join-Path $package 'licenses'

Push-Location -LiteralPath $workspace
$previousVisualProfile = $env:MC_PIXEL_CHECK_PROFILE
try {
    $env:MC_PIXEL_CHECK_PROFILE = if ($Playtest) { 'playtest' } else { 'dev' }
    cargo --config 'target.x86_64-pc-windows-msvc.rustflags=["-C","target-feature=+crt-static"]' build --release --locked --target $architecture -p engine-client
    if ($LASTEXITCODE -ne 0) { throw 'Windows release build failed' }
    $client = Join-Path $workspace "target\$architecture\release\engine-client.exe"
    & $client --check-item-visuals
    if ($LASTEXITCODE -ne 0) { throw 'Inventory visual validation failed' }

    $dependencyTree = @(cargo tree --locked --target $architecture -p engine-client -e normal,build --prefix none --format '{p}')
    if ($LASTEXITCODE -ne 0) { throw 'Could not resolve Windows dependency notices' }
    $packageNames = $dependencyTree | ForEach-Object {
        if ($_ -match '^([\w.-]+) v([^ ]+)' -and $Matches[1] -notin @('engine-client', 'engine-core', 'engine-store')) {
            $Matches[1] + '-' + $Matches[2]
        }
    } | Sort-Object -Unique

    $null = New-Item -ItemType Directory -Path $notices, $destination -Force
    Copy-Item -LiteralPath $client -Destination $package

    @"
@echo off
setlocal
pushd "%~dp0" || exit /b 1
$launch
set "NativeSandboxExit=%ERRORLEVEL%"
popd
if not "%NativeSandboxExit%"=="0" (
    echo Native Sandbox exited with error %NativeSandboxExit%.
    pause
)
exit /b %NativeSandboxExit%
"@ | Set-Content -LiteralPath (Join-Path $package 'Start.cmd') -Encoding ascii

    $guide = if ($RuntimeLab) {
        $fixtures = Join-Path $package 'fixtures\runtime-lab'
        $null = New-Item -ItemType Directory -Path $fixtures
        Copy-Item -LiteralPath 'fixtures/runtime-lab/smelter.json' -Destination $fixtures
        @"
# Native Sandbox 实时调试实验场 · Windows x64

将完整文件夹解压到可写目录，双击 Start.cmd。独立存档写在 worlds\runtime-lab.sqlite3。
点击窗口捕获鼠标，WASD 移动，Esc 释放。F5 或关窗保存。

1. 两台原生熔炉带有相同矿石和燃料。准星对准其中一台按 F7，在 200/100 Tick 的策略间切换。当前批次按原时长完成。
2. F8 装入试验熔炉。对准空地按 F10 放置。对准新机器，按 1 再按 E 投入矿石，按 2 再按 E 投入煤。R 取出成品。
3. 加工中按 F9 卸载。机器显示休眠，库存、进度和剩余燃料留在世界。按 F8 恢复，或保存重开后再按 F8。
4. 可在运行中编辑 fixtures\runtime-lab\smelter.json，调整 revision 和 cycle_ticks，保存后按 F8。state_schema 使用 1。新批次采用新时长，失败时继续使用上一份有效定义。

另开实验存档可运行 Start.cmd --world worlds\review.sqlite3。
"@
    } elseif ($Playtest) {
        @"
# Native Sandbox · 生存试玩版 · Windows x64

解压整个文件夹，双击 Start.cmd。选择「新建世界」，输入名称和种子，种子留空则随机，再选择「创建并进入」。
试玩存档位于 worlds\demo。回到世界菜单后可继续当前世界，也可以再建一个新世界。

WASD 移动，左键挖掘，右键交互。E 打开物品栏，B 快捷打开已装备的棉布背包。Shift 查看悬停物品的详情。
L 打开任务书，M 打开大地图，Tab 查世界与体感，F5 保存。Esc 暂停，可在画面设置开启全屏，或保存并返回主界面。
任务卡上点选物品，R 查获取，U 查用途，Esc 回到原卡。
在暂停菜单打开本世界的作弊模式后，对背包右侧图鉴物品按住 Shift 并左键点击，可直接领取一件。
石器时代在闭合圈舍首次驯养、完成小窑干烧并等首件陶器冷却可取，三项齐备后开放农耕时代。
农耕时代可以从仓储、灌溉、水力和窑场分别发展。五项工业化准备达成后，自动开放匠作交接页。
将 64 份净粮同时存入粮柜或带盖大罐，收获本茬经阀受灌的成熟作物，从水力石磨领出粗麦粉，从大陶窑取出砖或带盖大罐，从砖砌大炭坑取炭。顺序不限。
放好双格厨台后，可在任务书查看独立厨房章节。厨房、筑坝和采矿均不影响农耕结业。

本机使用的资源在打包时从项目的 MC_Pixel_Studio/assets 嵌入客户端。默认使用固定的 26.3 原版贴图，缺项使用项目内置素材。请按 Minecraft 使用条款保留原版资源的本地使用范围。
"@
    } else {
        @"
# Native Sandbox P2 · Windows x64

将整个文件夹解压到可写的本地目录，双击 Start.cmd。
开发菜单里的默认存档采用种子 1122，写在本目录的 worlds\survival-p2.sqlite3。
系统需要支持 DX12 或 Vulkan 的显卡驱动。

首次点击捕获鼠标，Esc 释放。WASD 移动、空格跳跃。
左键挖掘、右键放置，走近掉落物拾取。
滚轮遍历背包，数字 1–9 选择当前页。Tab 打开物品栏和图鉴，F4 查手持物用途。格位配方在物品栏或工作台制作，直接配方从图鉴提交。
对准熔炉按 E 投入选中矿石或燃料，按 R 取出产物。
选锄按 H 耕地，选种子按 G 播种，选面包按 Z 食用。Q 丢一件选中物品。
F5 或关闭窗口保存。

建议路线
1. 出生后去 x=-6, z=1 采木，制成木材和木棍。
2. 在 x=-3, z=2 附近徒手采普通石头，制作石镐与熔炉。x=4, z=2 可采煤，x=3, z=-2 有铁矿。
3. 放置熔炉，投入铁矿和煤。可以在加工途中保存重进，核对进度。
4. 出生点周围的野草可采种子，用锄准备地块后播种。

另开对照存档
Start.cmd --world worlds\review.sqlite3 --seed 1122
"@
    }
    $guide | Set-Content -LiteralPath (Join-Path $package '试玩说明.txt') -Encoding utf8BOM

    $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
    $registryCaches = @(Get-ChildItem -LiteralPath (Join-Path $cargoHome 'registry\src') -Directory)
    # These published crates omit some of their notice files. The URLs use their release commits.
    $missingNotices = @{
        'clipboard-win-5.4.3' = @('https://raw.githubusercontent.com/DoumanAsh/clipboard-win/ed27008ae5d1f10cfbb266de039f0fb35fd05a56/LICENSE')
        'dasp_sample-0.11.0' = @('https://raw.githubusercontent.com/RustAudio/dasp/97c3bb9b2363c0b46ac1633858bf1054fd02a980/LICENSE-MIT')

        'gpu-descriptor-0.3.2' = @('https://raw.githubusercontent.com/zakarumych/gpu-descriptor/bb28b4e55b742e0ea3e7a0968e7ee6287ba0e06a/COPYING', 'https://raw.githubusercontent.com/zakarumych/gpu-descriptor/bb28b4e55b742e0ea3e7a0968e7ee6287ba0e06a/license/MIT', 'https://raw.githubusercontent.com/zakarumych/gpu-descriptor/bb28b4e55b742e0ea3e7a0968e7ee6287ba0e06a/license/APACHE')
        'gpu-descriptor-types-0.2.0' = @('https://raw.githubusercontent.com/zakarumych/gpu-descriptor/9f2fb9546591322e7b77ee1e79385e01effd85e4/COPYING', 'https://raw.githubusercontent.com/zakarumych/gpu-descriptor/9f2fb9546591322e7b77ee1e79385e01effd85e4/license/MIT', 'https://raw.githubusercontent.com/zakarumych/gpu-descriptor/9f2fb9546591322e7b77ee1e79385e01effd85e4/license/APACHE')
        'hexf-parse-0.2.1' = @('https://raw.githubusercontent.com/lifthrasiir/hexf/4225763d744183d720f575ae96d04161b4d08ea0/README.md')
        'profiling-1.0.18' = @('https://raw.githubusercontent.com/aclysma/profiling/8271551172eb6fa4cba47369aedd93790c623df9/LICENSE-MIT', 'https://raw.githubusercontent.com/aclysma/profiling/8271551172eb6fa4cba47369aedd93790c623df9/LICENSE-APACHE')
        'spirv-0.4.0+sdk-1.4.341.0' = @('https://raw.githubusercontent.com/gfx-rs/rspirv/8afc3d0ac8e158128cd1410bb2e4b4c26ab11bb4/LICENSE')
    }

    $symphoniaSource = 'https://github.com/pdeljanov/Symphonia/tree/6d533f26150953a882a6a111ebd13f0abf7129d5'
    $symphoniaLicense = 'https://raw.githubusercontent.com/pdeljanov/Symphonia/6d533f26150953a882a6a111ebd13f0abf7129d5/LICENSE'

    $noticeIndex = foreach ($dependency in $packageNames) {
        $crate = $registryCaches | ForEach-Object { Join-Path $_.FullName $dependency } |
            Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
        if (-not $crate) { throw "No registry source directory found for $dependency" }

        $output = Join-Path $notices $dependency
        $null = New-Item -ItemType Directory -Path $output
        $licenseFiles = @(Get-ChildItem -LiteralPath $crate -File -Force |
            Where-Object Name -match '^(LICENSE|LICENCE|COPYING|COPYRIGHT|NOTICE|THIRD.PARTY)')
        foreach ($license in $licenseFiles) {
            Copy-Item -LiteralPath $license.FullName -Destination $output
        }
        if ($missingNotices.ContainsKey($dependency)) {
            foreach ($url in $missingNotices[$dependency]) {
                $file = ($url -split '/')[-1]
                Invoke-WebRequest -Uri $url -OutFile (Join-Path $output $file) -TimeoutSec 20
            }
        } elseif ($licenseFiles.Count -eq 0 -and $dependency -match '^symphonia(?:-[a-z-]+)?-0\.5\.5$') {
            $sharedLicense = Join-Path $notices 'Symphonia-MPL-2.0.txt'
            if (-not (Test-Path -LiteralPath $sharedLicense)) {
                Invoke-WebRequest -Uri $symphoniaLicense -OutFile $sharedLicense -TimeoutSec 20
            }
            Copy-Item -LiteralPath $sharedLicense -Destination (Join-Path $output 'LICENSE-MPL-2.0.txt')
        } elseif ($licenseFiles.Count -eq 0) {
            throw "Missing license notices for $dependency"
        }

        if ($dependency.StartsWith('libsqlite3-sys-')) {
            Get-Content -LiteralPath (Join-Path $crate 'sqlite3\sqlite3.h') -TotalCount 11 |
                Set-Content -LiteralPath (Join-Path $output 'SQLite-public-domain.txt') -Encoding utf8NoBOM
        }
        $licenseText = Select-String -LiteralPath (Join-Path $crate 'Cargo.toml') -Pattern '^license(?:-file)?\s*=' |
            Select-Object -First 1 -ExpandProperty Line
        "- $dependency   $licenseText"
    }

    $systemRoot = rustc --print sysroot
    if ($LASTEXITCODE -ne 0) { throw 'Could not find the Rust toolchain notices' }
    Copy-Item -LiteralPath (Join-Path $systemRoot 'share\doc\rust\COPYRIGHT-library.html') -Destination $notices
    $characterManifest = Join-Path $assetRoot 'characters.json'
    if (Test-Path -LiteralPath $characterManifest -PathType Leaf) {
        Copy-Item -LiteralPath $characterManifest -Destination (Join-Path $notices 'characters.json')
    }
    Copy-Item -LiteralPath (Join-Path $engineAssets 'DEJAVU-LICENSE.txt') -Destination $notices
    Copy-Item -LiteralPath (Join-Path $engineAssets 'NOTO-SANS-SC-OFL.txt') -Destination $notices
    Copy-Item -LiteralPath (Join-Path $engineAssets 'PLAYER-WORKWEAR-CC0.txt') -Destination $notices
    $t0Notices = Join-Path $notices 't0'
    New-Item -Path $t0Notices -ItemType Directory | Out-Null
    Get-ChildItem -LiteralPath (Join-Path $engineAssets 't0') -File |
        Where-Object { $_.Name -eq 'NOTICE.md' -or $_.Name -like 'LICENSE-*.txt' } |
        Copy-Item -Destination $t0Notices
    @(
        '# Third-party notices'
        ''
        'This index covers the Windows x64 client dependency tree, including build dependencies.'
        'License texts are under licenses/<package-version>. The Rust standard library notice is COPYRIGHT-library.html.'
        'DejaVu Sans and DejaVu Sans Bold are covered by licenses/DEJAVU-LICENSE.txt.'
        'Sandbox Catalog Sans is a subset of Noto Sans SC covered by licenses/NOTO-SANS-SC-OFL.txt.'
        'Player workwear uses Kenney Blocky Characters 2.0 (CC0), see licenses/PLAYER-WORKWEAR-CC0.txt.'
        'Any registered original characters are documented in licenses/characters.json.'
        'Stone Age prototype art sources and licenses are listed in licenses/t0/NOTICE.md.'
        "Symphonia 0.5.5 source is available at $symphoniaSource."
        ''
        $noticeIndex
    ) | Set-Content -LiteralPath (Join-Path $package 'THIRD-PARTY.txt') -Encoding utf8NoBOM

    $zip = Join-Path $staging "$BuildName.zip"
    Compress-Archive -LiteralPath $package -DestinationPath $zip -CompressionLevel Optimal
    Move-Item -LiteralPath $zip -Destination (Join-Path $destination "$BuildName.zip") -Force
    Get-Item -LiteralPath (Join-Path $destination "$BuildName.zip")
} finally {
    $env:MC_PIXEL_CHECK_PROFILE = $previousVisualProfile
    Pop-Location
}
