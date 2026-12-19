# 开发与验收指南

## 工作区与集成

`development` 是 Git 仓库。共用的 26.3 参考资源和策划文档在它的父目录。新 worktree 放在 `development` 旁边，保持工具所用的相对路径。从主开发目录执行以下命令，把示例分支名换成自己的任务名。

```powershell
git status --short --branch
git worktree add -b codex/example ..\development-codex-example main
Set-Location -LiteralPath ..\development-codex-example
git rev-parse --show-toplevel
```

只在自己的 worktree 开发。用 `git diff --stat` 和 `git status --short` 检查提交范围，交接时给出分支、提交和复现入口。集成在独立检出目录逐分支核对，完成全工作区测试后更新 `main`。已合入的干净 worktree 可用 `git merge --ff-only main` 同步基线。

## 构建与测试

从自己的 worktree 运行。Rust 版本由 `rust-toolchain.toml` 管理，Cargo 使用仓库的锁文件。小改动先跑对应包的测试，集成时跑全工作区。

```powershell
cargo test --locked -p engine-core
cargo fmt -p engine-core -p engine-store -p engine-client -p p0-lab --check
cargo test --workspace --release --locked
cargo build --release --locked -p engine-client
```

正常入口是 `target/release/engine-client.exe`。默认打开 Native Sandbox 生存试玩菜单，试玩存档位于 `worlds/demo`，画面设置保存在 `worlds/demo-video.json`。开发菜单使用 `--developer-menu`，其中保留调试实验入口和 F1 快捷返回。本地打包候选放在各自 worktree 的 `dist/`。指定世界时使用属于本 worktree 的文件。调试世界可用 `--runtime-lab --debug`，用 `control list` 确认会话，多个实例时用 `control --session <ID> status` 选择目标。

试玩版的外部美术绑定按物品或方块 ID 对照共享 [资源清单](../MC_Pixel_Studio/assets/bindings.json)。物品界面优先使用独立图标，缺图标时使用模型的侧上投影。正式出包检查最终图集与模型，缺少可用表现时按物品 ID 报错，并在生成 ZIP 前停止。开发侧可用 `engine-client.exe --check-item-visuals` 复核。换图后正常重建即可。 [登记与格式](../MC_Pixel_Studio/assets/README.md#按-id-绑定游戏资源)

### 陶窑燃料、图鉴与整理复核

在相同分辨率和 GUI 缩放下，从工作台和窑的背包分别查看烧成砖的用途。两处左栏的边距、标题、按钮和配方格应一致。检查收起、展开、滚动和指向物品查图鉴。砖泥按普通、耐热、铺地分别显示。烧砖卡按窑和成品区分，同一窑的同一成品保留自然通风和鼓风两种条件。

小窑取出普通烧成砖，在高级工作台用石锤敲成一份熟陶料。加入筛净黏土两份和一木杯水，拌出四份耐热砖泥。四联石模阴干或烘干后脱模。小窑放四块耐热干坯、一块木炭和一份引火物，点火后自动升温，在 880°C 以上保温 140 秒，冷却到 40°C 后可取高温砖。

木炭格上限 64。定型、修补与日常烧制共用燃料，修补只占用本次所需的一块木炭。验证中途重开、取回余炭、拆窑和取消烧制，确认未使用的炭仍在，已经用于点火的炭不退回。

在个人背包整理主栏。石框储物箱、木盒、棉布背包、储粮柜、带盖大陶罐和窖架分别提供容器和背包整理。两侧独立合堆、按类别和物品排列，保留食物批次和材料差异。核对快捷栏、装备、手上物品和合成格保持原位。

~~~powershell
$env:MC_PIXEL_CHECK_PROFILE = 'playtest'
cargo test --release --locked --workspace -- lookup:: kiln:: independently_built_large_kilns stone_age_pit_charcoal brick_molds_air_dry sorting_ sort_targets
~~~

### 纺线编绳复核

绳子沿用 `sandbox:grass_cord`。草纤维两份出一根，手纺的棉线或羊毛线任意两份出两根。在随身格、普通台或高级台分别查两张配方并补料，木织机仍以两份同种线织布。牵引、研究及其他用绳配方用同一个成品。图鉴保留“草绳”搜索词。

~~~powershell
cargo test --release --locked --workspace -- spun_cord crafting_cards_and_transfer bark_fiber
~~~

### 工位、薄件与餐具持物复核

已有图标、工具和专用造型保留各自的显示方式。其余有注册模型的设备使用中性模型和面 UV，按完整外廓缩放；双格农作台、肥液缸与木料机使用整机外形。第一人称检查板沿、玻璃底、碗口和液面与手掌的相对位置，第三人称检查屈肘承托和切割板的独立握姿。双耳煮锅的独立和装灶状态由共享资产的同一锅身体素源导出。

~~~powershell
cargo test --release --locked -p engine-client -- actor::tests
cargo fmt -p engine-client --check
~~~

复核范围为手持清单的 56 件待修项、另列的小窑核心、双耳煮锅及平煎锅。隔离世界逐件观察主手和副手，切换第三人称正视后复测。对照图位于此检出的 `target/held/review/index.html`。双耳锅分别在台面和砖灶上查看四向和俯视，检查细口与较宽锅口之间的四个转角。引擎包使用工作室的正式资源。图鉴、背包图标与世界掉落分流保持原有范围。

### 木水轮持物复核

手持与掉落用美术清单中缩到一格的完整木水轮，轮面转向玩家，保留原模型的逐面 UV。放置后继续绘制九格支座、轮体和轮轴。在独立存档选中木水轮，分别用切换主副手和丢弃操作检查轮体、叶片、支架和轮轴。

~~~powershell
cargo test --release --locked -p engine-client -- waterwheel_faces cutting_board_preserves
~~~

### 三路取水与末端用水复核

在木制传动场北侧增设并排的高岸木渠、轮斗提水、石坝直供及独立的清水和薄肥对照。48×80 样板从观景台朝北进入。先在空目录生成样板和读数，再用副本进游戏。测试环境变量仅控制是否写出文件。

~~~powershell
$env:WATER_LAB_DIR = Join-Path $PWD 'target/water-accepted'
New-Item -ItemType Directory -Force -Path $env:WATER_LAB_DIR | Out-Null
cargo test --release --locked -p engine-store --test survival_route compare_water_routes -- --nocapture
Remove-Item Env:WATER_LAB_DIR
~~~

`Water-Lab.sqlite3` 保留两边全开、已完成一单制肥的状态。改管、关阀、低存量、未封坝投料及湿磨均在副本中试验。`measurements.json` 的 `trace` 为启动 28 秒逐秒箱余量与供水，`lines.dist` 为主管、西喷头、东喷头实供，`areas` 按北到南逐行记录湿度。`cases` 包含三水源 × 两种主管 × 四种开阀组合，掩码 1 西、2 东。`sinks` 中管件数组为实供、请求、可达标志，母液以百分之一份计。`wet_mill` 是湿磨单每秒所取清水。

`annex` 包含北区的 16 和 17 格对照、三轮串联及四种合流状态。每组压力读数为实供、入口压力、管长、缺压。汇流分两路全开、仅坝、仅箱、都关，记录实供和压力。西北角坝芯 (5,5,−41) 留给玩家施工，手持石料捆点顶排，32 块余 10。空手右键坝芯或水箱看实时读数。旧 3×2 坝和库存决定压力的样板仅用于前后对照。

复核 `cargo test --locked --release -p engine-core --lib water_tests`，覆盖水面接岸、封底、有效水深、管路越高点、流量守恒、合流回灌和两轴向水轮接头。端口和轮底水流共用轮心的本地轴。闭阀仍装槽，拆掉两端收起槽体，实供时才绘制动态水面。水轮的槽体及两个端塞位于共享资产 `models/t1/first_route/wooden_waterwheel/race*.json`，没有独立掉落。工作室原套件仍供其他分支，本检出报告该绑定未使用。

使用独立副本和 `--capture-frame <PNG>` 时，加 `--capture-water-flow` 先推进到下一水力结算再按原机位拍照，加 `--capture-water-panel` 则拍当前准星对准的坝芯或水箱面板。两项不适用于正常启动。正式包用工作室脚本 `../MC_Pixel_Studio/tools/package-engine.ps1 -Workspace $PWD.Path -Mode Playtest`，不要发布到根目录试玩入口。

### 水轮、木制传动和负载复核

`farmstead/transmission.rs` 按实际端口建立物理网和离合器隔开的运行分组。拓扑在构件改变时重建，工作状态、来水、提水斗或负载变化时刷新供给与排队结果。原来的传动轴保留 `sandbox:short_axle`。新增木制转向箱、分动箱、离合器。三种模型从工作室 `tools/t1_wooden_drive.py` 及已有木制水力色板生成。只给相邻同向轴隐藏内端套。

在独立目录生成新的 48×32 测试档，检查完整水路、实际出料、断供再启和存读档。测试结束保留操作之前的样板。路径应指向本检出的试验文件，不要使用玩家存档。

~~~powershell
$env:DRIVE_YARD = Join-Path $PWD 'target/drive-yard.sqlite3'
cargo test --locked -p engine-store --test survival_route drive_yard:: -- --nocapture
cargo test --locked -p engine-core --lib -- transmission:: farmstead::irrigation
Remove-Item Env:DRIVE_YARD
~~~

可将上述样板复制到新目录，用工作室打包后的 `engine-client.exe --stone-age --world <副本> --render-radius 4 --view-radius 4` 联查。面向双轮线出生，身后是竖轴及高位水箱。按轴、机器和水阀分别核对负载、实际输出和水量。


在平底水道上让水横穿轮面。安装时点河床，轴心留空，轮缘可与流水共格。三格水位须沿轮面连续递减或递增，静水、垂直落水、只在下层流过或缺任一格都无动力。工程管路从底排任一端进水，另一端出水，三个过水格都计入该支路，阀门关断后在下一次供水结算停转。拆轮保留水。检查两种朝向、出区重载、炉窑风箱、提水斗、湿磨、搅拌、木作助力和自然生存制粉。

对准轮心侧面右键装传动轴，接轴端装机。观察传动轴随轮转动，在轴上看是否接设备，在设备上看供力或停机原因。高级台分别测试空闲、受助力木作、其他工单。断开或装提水斗时木作恢复手工速度。另查柜、架和台面侧放，落点下方无有效支撑应当失败且不扣物品。

~~~powershell
cargo test --release --locked --workspace -- wheel shaft axle milling_meters buckets_raise natural_sushi
~~~

### 任务书与交接复核

农耕章的格点和前后关系取自 `../mc_native_plan_v0.2/delivery/t1_radial_layout.json`、`t1_task_relations.csv`。在仓库根目录执行 `python -I -X utf8 tools/sync-t1-task-map.py`，检查生成的 `farming_map.rs`。事件写入和图标、图鉴入口分别见 `survival/farming_tasks.rs`、`survival.rs` 和 `handbook/farming_cards.rs`。结业汇总可先于地图显示已完成的成果。

~~~powershell
$env:MC_PIXEL_CHECK_PROFILE = 'playtest'
cargo test --workspace --release --locked -- handbook:: farming_tasks:: stone_bound_chest_requires glass_bottle_batch shared_food_processing_stays
~~~

六章全开时核对左栏的章节、交接目标和田块入口。全图检查高级工作台的第十三条接续按钮、石框储物箱和玻璃灌注的图鉴。开章时核对五个起点，厨房章核对独立设施和名菜星图。实拍请用独立存档，不改统一试玩世界。

### T1 玻璃与名菜实物复核

四联模按副存储，四腔占用原窑内四个坯位。空模快烧、玻璃熔制共用窑的温度、鼓风、燃料和冷却。窑格 0、1、2 保留木炭、引火物、装料与成品，大陶窑另有格 3 放装料坩埚。只在最后一件成品取走时返空坩埚。瓶装调料按实物格选择和扣量，烹饪时用原味型匹配。配比和试值见[工序清单](../mc_native_plan_v0.2/gameplay/t1_changes.md#四联陶模与玻璃灌注)。

31 道 T1 名菜的满份和半份在工作室清单中分别绑定为 `kitchen_model` 和 `kitchen_half_model`。换入同一专用色板，见工作室 [serving_studies](../MC_Pixel_Studio/assets/T1_SERVING_STUDIES.md)。小笼包采用 c_study，水果蛋糕的顶饰层仍用厨房色板。引擎需与共享资产一起构建。

~~~powershell
$env:MC_PIXEL_CHECK_PROFILE = 'playtest'
$env:CHEF_BATCH5_ACCEPTANCE_DIR = Join-Path (Get-Location).Path 'target/glass-review'
cargo test --workspace --release --locked -- glass_ bottled_vinegar brick_molds_air_dry kitchen_surface all_specialties_keep first_service_and_subsequent full_exhibition
cargo build -p engine-client --release --locked
& ./target/release/engine-client.exe --check-item-visuals
& ./target/release/engine-client.exe --stone-age --world ./target/glass-review/Six-half.sqlite3 --capture-frame ./target/glass-review/six-half.png
~~~

Glass-kiln 为装料待点火的大窑，Glassware 为玻璃杯瓶，Glass-spices 为调料架。Six 和 Servings-1 至 Servings-5 各有 full、half 两个实物档，覆盖全部 31 道名菜。Plated-full 和 Plated-half 验证玩家摆位下的寿司满盘、半盘与存读，Exhibition 验证满份陈列。测试用固定场地和指定材料，分别验证制模、取灰、烧制、停风、存读、分次取件、装瓶、调味返器和分餐。回放未覆盖从出生开始的连续生存过程。

### T1 石框储物箱复核

生存和实验场共用石框箱的 36 格、朝向、箱盖和内容物。石框箱接替旧方块编号 24。状态与物品均登记为 `sandbox:stone_bound_chest`，原版箱不再占用物品或实验配方条目。旧配方号 6 留空。实验场漏斗直接收取原材料，西侧炉口自动出料仅用于启用铁冶炼的实验规则。背包、快捷栏、图鉴和准星共用世界模型的闭盖投影。

```powershell
cargo test --release --locked -p engine-core advanced_recipe_access
cargo test --release --locked -p engine-store --test survival_route stone_bound_chest
cargo test --release --locked -p engine-client -- stone_chest held_seeds
```

生存回放从已有高级台和指定材料开始。检查第 32、36 格拖分、存读、快速取出、拆箱分开掉落以及普通储物不计粮仓。模型检查主体、活动盖与铰轴接触，实机另看开盖内侧和手持遮挡。储物箱不改变原有仓储任务的计量。

### 发布 Native Sandbox 生存试玩版

从集成检出打包。确认工作区测试、同版存读档和物品外观通过后，从项目主线的 `development` 运行发布脚本。`publish-playtest.ps1` 根据脚本所在仓库的父目录定位统一入口，位于其他目录的检出只提供已验收的 ZIP。

~~~powershell
pwsh -NoProfile -File ../MC_Pixel_Studio/tools/package-engine.ps1 -Workspace . -Mode Playtest
pwsh -NoProfile -File ./tools/publish-playtest.ps1 -PackagePath ./dist/NativeSandbox-Playtest-win-x64.zip
~~~

发布脚本也接受 `-PackagePath` 指定其他检出生成的已验收 ZIP。试玩者始终从 `试玩版/Start.cmd` 进入，存档和画面配置在 `试玩版/worlds/`。更新完成后入口指向 `runtime/playtest-<摘要>/engine-client.exe`，存档目录继续使用原来的位置。分支自身的验收产物仍从各自 worktree 读取。

## 多方块机器

在机器模块中以 `MultiblockDefinition` 登记格位、核心和端口。玩家逐块搭建的结构使用同一份定义生成图鉴整机和逐层视图。整件放置的物品只在普通用途条目说明占地、支撑和操作。既可手搭又可由预制件一次落成时，分别登记搭建和放置条目。修改结构时以同一份定义核对各朝向、核心提示、手搭和中途拆补。 [S09 的字段与交互约定](../mc_native_plan_v0.2/architecture/08_common_systems.md#s09-多方块机器的定义与维护)

## 画面和性能

合并性能专项时，按[联合验收记录](docs/performance-integration.md)核对默认入场、地表指纹、网格上传、画面与存档回放。

把状态验证交给自动测试、存档或 `control` 的读回。画面比较使用相同场景、机位、窗口和资源。固定画面走引擎截图入口，动态场景走 [回放录制](tools/visual-reference/record.py)，FPS、MSPT 和队列数据走 [压测脚本](tools/pressure/run.py)。

```powershell
& .\target\release\engine-client.exe --world worlds\review.sqlite3 --runtime-lab --capture-frame target\review.png
python -X utf8 tools/pressure/run.py --help
```

用隔离的测试实例复现输入与动作，避免向桌面全局发送按键。新存档、回放和帧时间记录归入本 worktree 的 `worlds/`、`target/` 或 `artifacts/runs/`。单次压力测试记录视距、内存上限、采样时段以及帧时间和模拟 Tick 两类结果。

新世界冷启动复测用 `tools/pressure/worldgen.py`，将每次运行的世界、日志和采样放在各自的 `target/worldgen/` 目录。半径参数以方块为单位。 [基准命令与数据定义](docs/worldgen-performance.md#基准与复现)

运行性能的同场 A/B 使用 [runtime.py](tools/pressure/runtime.py)。脚本创建新夹具，交替启动两个 Release 客户端，保存重开并比较权威数据。默认有 15 秒预热、60 秒采样和三轮对照，按需开启 GPU 时间戳。分配诊断使用独立的 `--features allocation-profile` 构建。 [运行性能审计、指标与命令](docs/runtime-performance.md)

## 字体和参考资源

界面文本与数字由 [字形图集](engine/client/src/font.rs) 统一绘制。拉丁文字和数量用 DejaVu Sans 常规与粗体，中文用内嵌的 Sandbox Catalog Sans。验收图、图表和字幕也从 [项目字体目录](../MC_Pixel_Studio/assets/engine) 取字。字体变更和许可一起评审。正式资源、内置回退与字体均从上一级项目的 [MC_Pixel_Studio/assets](../MC_Pixel_Studio/assets/README.md) 读取，构建时固定嵌入。开发时可用 `--resource-pack 26.3` 加载固定的 26.3 参考档案或兼容 ZIP。外部字体资源包、机器上的系统字体和临时下载的字体不进入界面或验收流程。

生成的原版参考衍生数据落在各自 worktree 的 `target/`。 [音效准备工具](tools/vanilla-reference/prepare-world-audio.py) 可复用共享对象缓存并核验 SHA-1，当前分支的音效映射写入本地。 [物品导出工具](tools/vanilla-catalog/export.py) 默认把结果写到 `target/vanilla-catalog/export`，以已有筛选表为选用状态来源。共享资料的发布使用显式输出路径。
