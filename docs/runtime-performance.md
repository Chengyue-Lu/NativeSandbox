# 游戏运行性能审计与优化

本轮从主线 `ad25f78b31fcef53d38523d6461c1e899a1fe9ff` 开始。审计覆盖进入世界后的运行链路和调用方。结合[现有性能验收记录](../README.md#256512-方块与-4-gib-压测)，检查了客户端、权威模拟、SQLite 存储、锁定依赖和压力脚本。世界生成在本专项的测量范围是主线程占用及其与网格、模拟、绘制的资源竞争。

## 代码审计

| 范围 | 已核对的实现和开销 |
| --- | --- |
| 图形 API 和 GPU | `Renderer::with_backend` 在 Windows 使用 wgpu 29.0.1 的 DX12 或 Vulkan。世界和第一人称模型使用独立深度处理，界面复用现有管线。常规设备请求使用基线功能，压测可以单独请求时间戳。 [设备和表面](../engine/client/src/render.rs#L316) |
| 静态网格 | 主线程捕获分段、邻域、天空列和工位外观，后台构建并在主线程上传。普通时两份在途，入场时每个 worker 可有两份在途。脏分段用待处理集合合并，接收时按分段和材质版本淘汰旧结果。已开始的过期构建会完成。 [MeshWorker::poll](../engine/client/src/mesh.rs#L648) |
| 面生成与光照 | 客户端用 block-mesh 生成单位面，另处理特殊形状。每顶点 32 字节，光照打包为位字段。网格任务做邻域光照传播。面剔除覆盖标准方块及叶片、玻璃、流体和部分高度方块。 [网格构建](../engine/client/src/mesh.rs#L917) |
| 可见性和提交 | 按水平范围、距离和视锥取分段，实心分段各自绑定并绘制，分段离开区域后按宽限期淘汰。旧透明路径每帧重排并上传顶点，静止画面也会产生相同工作。 [Renderer::draw_frame](../engine/client/src/render.rs#L1065) |
| 动态对象 | 掉落物、箱盖、天气和蒸汽已实例化。箱体和部分附件由分段烘焙。牲畜部件由 CPU 生成实例，水轮、风箱、木车和人物的部件顶点走动态缓冲。箱盖每帧全体扫描后按视锥筛选。 [动物实例](../engine/client/src/mesh.rs#L2718) · [水轮](../engine/client/src/mesh.rs#L4170) |
| 世界状态和线程 | 窗口线程推进常态 50 ms 的权威 Tick，并在同一线程准备画面。输入、Tick 提交与保存由它持有。网格任务接收捕获的副本，经有界队列分派，接收端用一个互斥锁共享。后台网格构建无需访问世界写锁。 [App::update](../engine/client/src/main.rs#L1745) · [MeshWorker::new](../engine/client/src/mesh.rs#L229) |
| 流式与任务预算 | Tick 补载权威页，画面线程准备预览页、天空列、网格输入及 GPU 上传。网格优先级参考距离、相机高度和朝向，生成、网格、上传、存档和重载各自使用运行上限。 [权威页](../engine/core/src/game.rs#L348) · [预览页](../engine/client/src/mesh.rs#L514) |
| 数据布局 | 世界按分段坐标索引页面。分段放 4,096 个连续 u32 状态，流体和果点另存。每份网格任务复制带光照邻域的数据及模型输入。 [World](../engine/core/src/simulation.rs#L199) · [DenseSection](../engine/core/src/voxel.rs#L78) · [capture_cells](../engine/client/src/mesh.rs#L821) |
| 工业与物流 | 熔炉已有运行队列。物流通过按位置索引的端口、有序漏斗访问和冷却期，仍逐项判断漏斗能否传输。水工工位按周期汇集工单和树苗请求、批量结算实际水量。 [库存接口](../engine/core/src/inventory_port.rs#L321) · [水工结算](../engine/core/src/farmstead/irrigation.rs#L265) |
| 规则与实体 | 普通流体、火和信号有按到期和脏状态处理的路径，有限流体有单独队列。农业、畜牧和工位各用自己的状态和时间，动物有局部活动与接触检查。统一高密度实体 broad phase 属于后续采样。 [世界规则](../engine/core/src/survival.rs#L9263) · [工位和生物](../engine/core/src/survival.rs#L9568) |
| 地图和界面 | 小地图和大地图有增量缓存，图鉴按状态同步，字形复用图集，HUD 走统一顶点批。物品目录已按可见行生成格子，筛选与分组行仍从当前目录建立。 [小地图](../engine/client/src/cartography.rs#L630) · [图鉴](../engine/client/src/lookup.rs#L104) · [目录可见行](../engine/client/src/catalog.rs#L410) |
| 保存与重载 | 保存调用同步建快照、编码和提交带修订号检查的 SQLite 事务。数据库可跳过相同分段的写入，扫描和编码仍发生。重载在窗口线程读取、解析、应用图集，再刷新网格的资源版本。 [保存事务](../engine/store/src/lib.rs#L402) · [资源重载](../engine/client/src/main.rs#L3866) |
| 首方功能开关 | 中继器在进入遍历前检查开关，关闭时 `use_relay` 拒绝专项交互，方块与计数照常保存。其他功能各自持有规则和状态。 [Tick](../engine/core/src/game.rs#L987) · [交互](../engine/core/src/game.rs#L1450) |
| Release | Workspace 固定 Rust 1.96.1 和锁定依赖。未定义局部 Release profile，使用 Cargo 默认设置。本轮构建读取工作室共用资产，DX12 和 Vulkan 来自同一个可执行文件。 [Cargo.toml](../Cargo.toml) |

## 优化技术覆盖矩阵

| 技术 | 状态 | 当前覆盖和待测条件 |
| --- | --- | --- |
| 分段网格、面剔除 | 已实现 | 客户端单位面和各类特殊几何。 |
| Greedy Meshing | 部分实现 | P0 有贪心合并和对照，客户端尚未使用。合面需保持纹理重复、顶点光照和液面几何。 |
| 紧凑顶点和共享模型 | 部分实现 | 已有位打包光照和共享模型，绝对坐标与每面六顶点仍有压缩空间。 |
| 脏状态、局部重建、后台构建 | 已实现 | 重建范围为分段及光照邻域，网格任务异步执行。 |
| 过期任务取消 | 部分实现 | 结果按版本丢弃。开始或处于队列中的旧任务仍可能消耗 CPU。 |
| GPU Arena、持久映射、合并绘制 | 部分实现 | 动态和透明几何批次复用，实心分段各自分配和绘制。通用 Arena 与持久暂存未实现。 |
| Frustum / distance culling | 已实现 | 分段和部分动态路径已有剔除。 |
| Occlusion、Hi-Z、实例压缩、Indirect、Multi-Draw | 尚未实现 | 等建成复杂遮挡场景后验证漏剔、GPU 收益和提交开销。 |
| Meshlet、Mesh Shader、NVIDIA 专用路径 | 不适用于当前基线路径 | 先在公共 DX12/Vulkan 能力内对照 GPU 数据。 |
| 静动拆分、实例、参数化动画 | 部分实现 | 箱盖和常见粒子有实例，机械部件走动态顶点。复杂骨骼、动画 LOD、传送带货物和微缩网格待相应内容落地。 |
| LOD、分层串流、视距解耦 | 部分实现 | 画面视距与权威驻留分离，远景使用原尺度网格，尚无分层数据和接缝处理。 |
| 事件驱动、队列和局部传播 | 部分实现 | 流体、信号、火和部分熔炼已有到期工作。仍有周期性设备和实体遍历。 |
| 增量拓扑、配方索引、生产订单 | 部分实现 | 水工、流体和工单有专用索引与队列，跨机器的通用拓扑及自动合成待实际玩法。 |
| 实体空间索引、两阶段碰撞 | 部分实现 | 方块查询局部有界，统一实体索引和高密度 broad phase 待验证。 |
| 区域并行、单区并行、任务图、工作窃取 | 尚未实现 | 权威状态单所有者，已有网格并行。安全的计算/提交拆分须通过确定性和守恒测试。 |
| 数据局部性、临时池与分配 | 部分实现 | 分段体素连续，GPU 动态缓冲复用。网格输入与界面仍有临时分配，按采样逐项处理。 |
| 统一预算、异步保存和重载 | 尚未实现 | 各环节已有局部上限。统一预算要结合关键路径耗时和资源欠账设计。 |
| GUI / HUD 缓存、长列表虚拟化、按需资源 | 部分实现 | 已有地图、字形、图鉴缓存和目录可见行绘制。目录搜索与布局重建、资源缓存淘汰需在更大规模上压测。 |
| 首方按系统退出调度 | 部分实现 | 中继器有实测路径。复杂功能的统一注册和队列撤销需随系统接入。 |
| SIMD、PGO、锁竞争归因 | 需要进一步测试 | 用相同输入验证热点和总成本。锁等待需要线程级事件或调用栈。 |

## 已实施优化

**透明几何。** 透明分段持有上传版本。可见的透明分段或版本变化时重建合并顶点缓冲。相机位置或朝向变化时，按原深度公式计算索引。同深度保持原分段与面顺序。几何、版本、可见集合和相机稳定时直接复用两个缓冲。每面使用六个 u32 索引，原透明批次每面上传六个 32 字节顶点。缓存增加了索引缓冲和 CPU 辅助数组。 [BlendedBatch](../engine/client/src/render.rs#L89)

**光照。** 预计算注册方块的静态发光级、遮光损耗和下表面阻光标志。燃烧熔炉仍由各网格 job 的状态决定发光。传播队列、衰减和跨区块采样继续走现有代码。单个 job 的光照工作量下降，整帧结果还取决于主线程、交换链和队列。 [lighting::propagate](../engine/core/src/lighting.rs#L258)

## 可重复基准

```powershell
cargo build --release --locked -p engine-client -p engine-store --bin engine-client --example baseline
python -X utf8 tools/pressure/runtime.py artifacts/runs/runtime-perf-local --case construction --case construction-motion --gpu
python -X utf8 tools/pressure/runtime.py artifacts/runs/runtime-perf-all --case all --mode capped --trials 1
```

对照运行传入 `--before <参考引擎.exe> --after <候选引擎.exe>` 及对应的 `--before-revision`、`--after-revision`。参考提交 `4f26119` 带同一采集协议，渲染和光照沿用优化前实现。每场只生成一次夹具，各轮从它复制。结束后调用 Rust 加载器重开，A/B 对照世界元数据和存档分段。夹具、采样参数和版本存入 `manifest.json`。原始 CSV、JSON、PNG 和 SQLite 位于附带 worktree 的 `artifacts/runs/`。[逐轮数据汇总](runtime-performance-results.json)随分支保存。

默认每轮为 15 秒预热、60 秒采样和三次独立试次。限帧用 120 FPS 配 FIFO。不限帧用 Immediate 和 0 软件限帧。默认 1600×1000，使用本地 26.3 资料、平滑光照和固定 Tick 路线。采样覆盖实际窗口运行，入场等待和末尾保存另计。客户端沿用现有回放模式的固定输入和音乐进度抑制。

| 要求场景 | 参数 | 实际负载 |
| --- | --- | --- |
| 自然世界、森林 | `natural`、`forest` | 种子 1122 的石器生存世界。森林选最近可站立的林地并固定世界和机位。 |
| 高速移动与区块流送 | `stream` | 经典流式世界重复疾跑和快转。 |
| 高频方块修改 | `edits` | 500 档工业物件，按回放触发水、岩浆、成岩与采集。 |
| 实体和动画 | `entities` | 1,000 个分散、浮动的掉落物。高密度牲畜动画还需单独验证。 |
| 工业机械和动态模型 | `mechanisms` | 1,000 个箱盖交错开合，充当参数化动画实例的合成负载。 |
| 工业机器 | `machines` | 1,000 台实际熔炉。 |
| 电网及物流 | `logistics`、`signals` | 1,000 档同区域漏斗和熔炉。信号线网作为电网拓扑压力的替代负载。 |
| 红石电路 | `signals` | 256 组开关、12 段导线和执行器，走原生信号更新。 |
| 复杂建筑 | `construction`、`construction-motion` | 叠层玻璃墙和通行走廊。静止保留机位，移动穿行同一几何。 |
| 大视距及 LOD | `large-view` | 512 格实际画面半径，使用现有原尺度地形。 |
| UI 和物品列表 | `ui` | 打开背包和物品目录，世界继续推进。 |
| 自动存档与后台任务 | `saves` | 固定 Tick 调用保存入口，同时持续改地形和流体。 |
| 资源重载 | `reload` | 在完整场景内重读同一 26.3 包，走 F6 使用的路径。 |
| 功能启停 | `feature` | 512 个中继器按 Tick 开关，重开后核对计数。 |
| 长时间运行及世界重复加载 | `long` | 600 秒流送，每个试次另起进程并读回保存结果。 |

### 指标口径

- FPS 用观测窗口墙钟和成功提交的帧数。P95/P99/P99.9 用最近秩，1% 和 0.1% Low 为最慢一组帧的平均耗时的倒数。
- CPU 侧记录 redraw、取图、提交/呈现、视锥查询、透明准备、编码和网格主线程步骤。redraw 去掉取图及提交/呈现后的量仍含 OS 调度等待。GPU 采样为世界第一 pass 到最后 pass 的时间戳差，覆盖实际 draw，不含等待桌面合成和屏幕出光。异步回读缺样按实际覆盖率报告。
- TPS 按窗口的实际 Tick 数量，MSPT 用每个 Tick 的墙钟时间。另采流送装卸、移动、动作、流体/火/信号、工位/农业和动物阶段的采样。记录超过 50 ms 的 Tick、待执行 Tick 和表面取图失败。
- 网格队列、构建、光照和等待领取按 job 累计。主线程的捕获、天空列和上传按帧计时。累计 worker 工作量、帧内墙钟、任务跨帧等待要分别解读。
- Windows 约每秒采样工作集、私有提交和 WDDM 本地显存。`--cap-memory` 可记录 4 GiB Job Object 限制下的峰值提交。几何统计包含 draw call、GPU 实例、提交三角形、几何缓冲创建和上载字节。贴图、驱动暂存和系统分配由对应采样覆盖。
- 有透明面且无需透明缓冲写入的帧计入透明缓存命中。可选 `allocation-profile` Release 输出 Rust 全局分配器计数和申请字节，正式 Release 默认关闭。锁等待需配合线程级调度记录，WPR 的 CPU Usage (Precise) 可按线程、等待调用栈与 ready 线程定位。 [WPR/WPA 指标](https://learn.microsoft.com/en-us/troubleshoot/windows-server/support-tools/support-tools-xperf-wpa-wpr) · [stats_alloc](https://docs.rs/stats_alloc/0.1.10/stats_alloc/)

## 实测与回归

### DX12 三轮玻璃建筑对照

2026-12-13，Core Ultra 7 255H（16 逻辑处理器）、RTX 5060 Laptop GPU（驱动 32.0.16.1656）、约 31.7 GiB 系统内存、Windows 11 Build 26300、平衡电源计划。参考 `4f26119`，候选 `b7d9025`。两者使用相同 Release 工具链、1600×1000、26.3 包、平滑光照、192 格画面和准备半径、相同夹具和静止相机。每个模式先预热 15 秒，再测 60 秒，前后各三轮。表内为各轮指标的中位数。 [测试清单](../artifacts/runs/runtime-construction-ab/manifest.json) · [逐轮索引](../artifacts/runs/runtime-construction-ab/runs.json)

| 呈现与版本 | FPS | 1% Low | 0.1% Low | P95 ms | P99 ms | P99.9 ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 120 FPS FIFO，优化前 | 113.76 | 78.00 | 71.38 | 11.53 | 12.40 | 13.35 |
| 120 FPS FIFO，优化后 | 115.68 | 92.19 | 76.59 | 9.14 | 9.65 | 12.51 |
| Immediate，不限帧，优化前 | 200.91 | 126.63 | 97.47 | 6.05 | 7.00 | 9.37 |
| Immediate，不限帧，优化后 | 1,414.08 | 464.15 | 286.61 | 1.29 | 1.80 | 2.55 |

不限帧时，去掉取图和提交/呈现的 redraw 中位时间从 4.027 ms 降至 0.127 ms。GPU pass 中位时间从 0.1900 ms 到 0.1899 ms，透明几何从每帧 9,870,144 字节到稳态零上传。私有提交量的逐轮峰值中位数从 891.5 MiB 到 898.9 MiB，WDDM 本地显存两组均约 197.9 MiB。该场景提交三角形和 draw 以逐帧记录为准。优化后不限帧三轮约为 1,463、1,414 和 849 FPS。第三轮 CPU redraw 和提交耗时同时上升，GPU pass 中位数接近前两轮，透明缓冲仍全程命中。原因尚待线程级跟踪，各轮均纳入统计。12 次回放的权威元数据和分段指纹一致，均约 20 TPS。 [逐轮数据](../artifacts/runs/runtime-construction-ab/runs.json)

移动玻璃建筑的 8 秒探索性 A/B 从 582.7 到 967.9 FPS，帧时间 P99 从 2.86 到 1.83 ms，每帧平均透明批字节由 3.86 MB 到 0.55 MB。自然场景的一轮短对照 P99 为 1.35 和 1.36 ms，稳态透明上传下降，长尾接近。这里使用短测定位变化范围。 [四场景前后短测](../artifacts/runs/runtime-indexed-check/runs.json)

### 独立光照对照

两轮分别以 15 秒预热和 15 秒采样运行 500 档高频改块，用相同透明绘制，只增加光学属性查表。平均每个完成网格的光照工作由 779 到 503 µs、由 879 到 495 µs。测量区的完成量约 4,800 个，采样结束时的权威状态一致，每轮均守恒 32,000 份铁矿和铁锭总量。第一轮帧 P99 由 1.37 到 1.45 ms，第二轮由 2.13 到 1.52 ms。它证明该回放的光照工作减少，帧时间改善在两轮间有波动。

两轮候选的总进程私有提交峰值约 1,825 MiB，基线约 1,636 MiB。上升出现在启动后约 5 秒，20 秒后的提交量中位数均约 1,517 MiB，WDDM 本地显存约 966 MiB。初期并行负载与短时内存峰值仍需进一步归因。 [光照 A/B](../artifacts/runs/runtime-optics-check/runs.json)

### 正确性与额外诊断

- 全工作区 `cargo test --workspace --release --locked` 共 596 项通过，覆盖保存重开、提交回滚、跨分段光照、流体和现有玩法回放。新增测试验证相机转向或出现同深度面时的索引顺序。`cargo fmt` 检查通过。 [Release 测试日志](../artifacts/runs/runtime-validation/workspace-tests-final.log)
- DX12 的玻璃建筑和自然世界参考帧，优化前后各自 PNG 字节一致。自然世界首次用 8 个分段半径的固定截图入口，15 秒截止时网格未就绪，随后在同机位以 2 个分段完成画面对照。性能对照保持表中半径。 [玻璃建筑](../artifacts/runs/runtime-validation/construction-after.png) · [自然世界](../artifacts/runs/runtime-validation/natural-after.png) · [字节对照](../artifacts/runs/runtime-validation/frames.jsonl)
- Vulkan 的 5 秒 FIFO 前后各一轮均采得 581 条 GPU 时间戳，结束 Tick 和存档指纹相同。 [Vulkan 核验](../artifacts/runs/runtime-vulkan-check/runs.json)
- 独立分配诊断在改块负载的 15 秒内记录到 419,075 次分配、378,393 次重新分配和 4.75 GB 申请量，约 27,929 次分配每秒、316.7 MB 每秒。该组用于定位 Rust 堆工作量，采样主表使用默认分配器。 [分配诊断](../artifacts/runs/runtime-allocation-check/edits/capped-1-after/summary.json)

### 场景覆盖与操作响应

整套窗口短测固定 15 秒预热、5 秒采样和 120 FPS FIFO。同区域的 1,000 档物流在采样区执行了 12,000 次漏斗转移。箱盖场景完成 2,000 次打开和 2,000 次关闭。中继器试次包含 512 个对象，重开后的每个计数都是 350，关闭期间的 Tick 按测试脚本从计数中扣除。UI 走真实背包开合。初版红石脚本的通用地形指令被受管理方块的校验拒绝，这个试次从性能汇总剔除。红石的修正版通过专用回放动作复用原生开关逻辑，并检查动力是否到达导线和执行器。 [批量场景索引](../artifacts/runs/runtime-scenario-check/runs.json)

保存场在采样区同步保存耗时 193.88 ms，最大呈现间隔 196.63 ms。资源重载同步耗时 133.56 ms，最大呈现间隔 143.52 ms。两组的 P99 都约为 10 ms，说明低频操作阻塞还需查看单次持续时间和最大帧。 [保存](../artifacts/runs/runtime-scenario-check/saves/capped-1-after/summary.json) · [重载](../artifacts/runs/runtime-scenario-check/reload/capped-1-after/summary.json)

经典流式世界在 192 格显示、256 格准备范围内跑完 15 秒预热和 600 秒采样，平均 115.55 FPS，P99/P99.9 为 9.70/12.51 ms，采样交付 69,330 帧与 12,000 Tick，平均 20.00 TPS，Tick 无积压。一次 95.62 ms 帧发生于启动后约 463 秒，读到的 redraw 1.96 ms、取图 0.026 ms、网格队列与在途均为零。根因待线程级记录。本地显存中位数在第 60–120 秒与第 550–610 秒均为 703.6 MiB。对应私有提交为 1,130.22 与 1,130.23 MiB。存档在 Tick 12,300 重开并确认 60 个驻留分段。 [长测汇总](../artifacts/runs/runtime-long-check/long/capped-1-after/summary.json) · [内存轨迹](../artifacts/runs/runtime-long-check/long/capped-1-after/memory.csv)

红石修正版的采样区为 20 秒，按 Tick 切换 256 组开关。重开时读到 256 个打开开关、3,072 个带电线格和 256 个启动执行器，Tick P99 为 0.45 ms。合计覆盖并核验 17 个场景配置，真实电网、复杂机械和 LOD 仍用表中的替代负载。 [红石复验](../artifacts/runs/runtime-signals-confirmed/signals/capped-1-after/summary.json)

另用既有 256/512 格、4 GiB 压力入口追加单世界 10,000 漏斗，保留各 1,000 台熔炉和箱体。DX12 FIFO 在 15 秒采样内达到 165.0 FPS、约 20 TPS，帧 P99 为 6.64 ms，Tick P99 为 2.19 ms，模拟无积压。采样区有 368,249 次漏斗转移，末尾保留 190,000 份循环石料、64,000 份铁矿与铁锭总量，SQLite 在 Tick 600 重开。4 GiB 限制下的进程私有提交峰值为 1,664 MiB。这组是当前物流模型的规模观测。 [10,000 漏斗测量](../artifacts/runs/runtime-logistics-10000/target-chests-1000-stagger-15-hoppers-10000/summary.json)






## 已知限制

- 端到端主对照在一台 Windows/NVIDIA 主机完成，Vulkan 只做功能与时间戳复查。GPU 时间覆盖渲染 pass，真实输入至屏幕出光还需独立测量。锁归因需要带线程和调用栈的采样。
- 电网、GT/AE2 生产、Create 式机械、微缩网格、复杂骨骼和 LOD 尚无可验收的原生负载。替代场景分别走已有的信号、物流、参数实例和全分辨率地形。
- 全套场景的短测用于覆盖校验。持续运行与多次采用新进程重开的证据覆盖当前流式世界，同进程的连续进出世界与资源生命周期还有待单独跟踪。
- 高频改块的光照查表压低了 worker 开销，启动阶段的进程私有提交呈现短时峰值。保存与重载继续同步执行，统一动态后台预算需在阻塞证据基础上接入。

## 后续优化优先级

1. 先按保存、资源重载、网格捕获和权威加载的墙钟排优先级。保存拆分到快照准备、编码、写入与重开，事务提交校验修订。重载先试后台解码与帧边界发布资源版本。
2. 淘汰旧网格任务，统一预览、上传、地图、异步资源等可延后的工作预算。前台输入、Tick 和可见几何先行。按负载调节重建与上传上限，按现有顺序结算加工、流体和时间规则。用疾跑、改块和保存同时发生的场景观察队列欠账。
3. 在已有水工和漏斗上做同一区域 1k/10k 个对象的活跃、阻塞及空闲对照。网络拓扑按局部版本失效，配方索引以设备、材料和规则版本为键。独立网络计算可从不可变视图开始，回到固定 Tick 按稳定顺序验证库存版本并提交差量。扩大并行前应通过流体、物品和能源账本对照。
4. 大量机械和实体先共享模型与参数实例，分别测准备、提交和 GPU。远景原型验证独立 LOD 存储、接缝、编辑后传播和内存上限。区域 Arena、Hi-Z、间接提交和 Mesh Shader 由测得的对应瓶颈决定是否推进。
5. 原生功能持久化方块、物品、模型、碰撞和状态。关闭时撤销该系统的专项任务和临时缓存，重启时按保存状态恢复调度。第三方热加载由扩展协议的所有权、隔离和资源释放决定。对每个启停路径核对交互和旧存档。

第三方源码和公开测试的阅读范围见[技术参考](runtime-performance-references.md)。
