# 世界生成与新世界冷启动性能审计

对照主线是 `ad25f78`。`a044da6` 在该版本上加入计时和可调半径的基准入口。该对照沿用主线的 256 格阻塞式菜单与任务调度。优化实测版本为 `cbd7ef1`。基准世界为 T0 石器与农耕，种子 `1122`，生成器 v17，正常树木密度。

本报告保留世界生成专项的独立基准。主线后续扩大了深河床的网格选取范围，集成版的页数和地表指纹请核对[联合验收记录](performance-integration.md)。

## 主线路径与瓶颈

- 玩家在世界菜单确认名称和种子后，客户端先显示加载页，再打开 SQLite、读取地图、推导出生点并建立实体与模拟所需的驻留页。该种子首次同步生成半径 1 分段的 9 个水平区块、90 个 16³ 页。创建事务立即保存名称、种子、版本与复原所需元数据。后续由正常模拟将驻留范围扩至半径 2，每 Tick 最多加载 2 页。 [创建入口](../engine/client/src/launcher.rs) · [世界初始化](../engine/core/src/game.rs) · [存档事务](../engine/store/src/lib.rs)
- 旧入口枚举出生点周围 Chebyshev 半径 16 分段的正方形。256 格对应 33 × 33 = 1,089 个水平区块。每个区块以地表和树冠范围选取若干网格页，再合入已驻留页，本种子实际等待 2,765 个页结果。地表上下包络逐区块同步采样，建网格时主线程以 3 × 3 × 3 邻页收集 15 格光照边界。绘制范围和网格准备范围的边缘还需一圈邻区块，256 格时扩为 35 × 35。 [预览与网格调度](../engine/client/src/mesh.rs) · [视野距离](../engine/client/src/view.rs)
- 现有地形是以 64 位坐标哈希为基础的整数二维值噪声。先用多个固定尺度的网格角值做线性或平滑双线性插值，再在每页 256 个水平点上计算地表、群系、河床和岩层。v17 的河网还以域扭曲和三类格点的距离差形成水道，其中距离差使用 `f32` 平方根。每格最终材料受柱面高度、水位、局部洞穴和矿体形状判定影响。洞穴和矿体分别以 96 格、64/192 格锚定网格候选。草木、作物等装饰从坐标和种子确定，树冠会重放边界外锚点。T0 主路径使用平坦 `u32[4096]` 页与局部写入，初始填充绕过玩家编辑、事件与邻方块通知。早期非流式 `terrain::generate` 才使用批量 `BlockEdit`。 [生成算法](../engine/core/src/terrain/geology.rs) · [河网](../engine/core/src/terrain/geology/river_network.rs) · [页存储](../engine/core/src/voxel.rs) · [早期地形](../engine/core/src/terrain.rs)
- 旧流程在主线程串行生成预览邻页、计算直达天光，并为 4 个网格线程准备快照。相同水平区块每个 y 页会重算 256 个地形柱，天光从高向低也独立生成缺页。网格线程领取任务时共享接收锁，取出任务后各自运行；锁范围和队列有界，首轮测量的主要证据指向串行工作与调度扫描。旧调度每派一页在待办集中查找最小优先级，半径放大后重复遍历成倍增长。一个光照/网格任务的 46³ 个 `Option<u32>` 边界样本约 761 KiB，还会分配光级与顶点临时数组。这里的缓存判断来自调用、分配和实测阶段时间，硬件 L1/L2 命中率与锁等待未单独采集。 [主循环](../engine/client/src/main.rs) · [网格与快照](../engine/client/src/mesh.rs) · [天光与传播](../engine/core/src/lighting.rs)
- 旧可游玩门槛必须等目标页完成直达天光、传播、网格构建和主线程 GPU 缓冲提交，再进行首次地图调查并提交世界帧。GPU 队列提交与物理扫描输出采用不同事件，本报告的世界帧时刻由客户端呈现成功记录。新建存档的事务仍提供落盘确认。洁净地形预览可由种子复原，数据库主要保存元数据、编辑与其他需要持久化的游戏状态。 [上传与绘制](../engine/client/src/render.rs) · [地图](../engine/client/src/cartography.rs) · [保存快照](../engine/core/src/game.rs)

## 参考项目与取舍

| 项目 | 读过的实现与公开证据 | 对本引擎的判断 |
| --- | --- | --- |
| C2ME | 源码 `82d99eb` 的调度器按区块级别与 Chebyshev 距离更新优先级，异步动作通过区域锁令牌保护阶段依赖。密度函数由 AST 转成可生成 JVM 字节码的节点。其 26.2、Terratonic + Terralith 公开数据在 16 线程约 458 区块/秒，发布记录另报 26.1.2 的 Tectonic 默认配置开启 DFC 提升约 90%。 [调度源码](https://github.com/RelativityMC/C2ME-fabric/blob/82d99eb595d56ad8a03aee0dd29a38ee746f7e2e/c2me-base/src/main/java/com/ishland/c2me/base/common/scheduler/SchedulingManager.java) · [字节码后端](https://github.com/RelativityMC/C2ME-fabric/blob/82d99eb595d56ad8a03aee0dd29a38ee746f7e2e/c2me-opts-dfc/src/main/java/com/ishland/c2me/opts/dfc/common/gen/jvm/BytecodeGen.java) · [公开基准](https://modrinth.com/mod/c2me-fabric?version=1.21) · [DFC 发布说明](https://github.com/RelativityMC/C2ME-fabric/releases/tag/0.4.1%2Bbeta.1) | 自研独立地形页只需要坐标、判断版本及邻域采样。把依赖边设在网格前的邻页准备，结合出生点距离和有限队列。现有 Rust 生成步骤已经静态编译，密度图执行器的适用点是未来的数据驱动生成。 |
| C2ME OpenCL | 同份源码以 2×2 或 4×4 区块运行批处理，公开实现有设备程序编译、插值缓存、噪声与群系 kernel 及读回。Modrinth 标为实验性，目前覆盖噪声和群系。第三方在 i5-14600KF + RTX 3060、Java 26.1.2、1024 格下报告 C2ME 约 343、OpenCL 约 477 区块/秒，地表附近的材质边界有可观测差异。 [批处理源码](https://github.com/RelativityMC/C2ME-fabric/blob/82d99eb595d56ad8a03aee0dd29a38ee746f7e2e/c2me-opts-accel-opencl/src/main/java/com/ishland/c2me/opts/accel/opencl/common/gen/CLServerBatchedBiomeNoiseContext.java) · [模组说明](https://modrinth.com/project/c2me-ocl) · [独立测量与方块对照](https://github.com/tsurutanmen/minecraft-server-parallelism#1-chunk-generation) | 先减少串行与重复工作。GPU 原型需要单独计编译、传输、队列和渲染争用，并验证边界和逐块一致性。 |
| FastNoise2 | `c35d604` 的 Fractal 节点以向量类型调用子节点，在 SIMD lane 内组合权重和多层噪声。基准使用 2D/3D/4D 的位置数组和不同指令集，报告样本吞吐量。Win64/MSVC 的公开测试在 i7-7820X 固定 3.60 GHz、Wine 6.0.3 的条件下重复九次。Rust `fastnoise2` 是 C++ 的 `fastnoise2-sys` 封装，提供批量网格调用。 [Fractal 实现](https://github.com/Auburn/FastNoise2/blob/c35d6041ce7efc05bc84e26d762f6a38d2dcc71e/include/FastNoise/Generators/Fractal.inl) · [微基准与结果](https://github.com/Auburn/FastNoise2/blob/c35d6041ce7efc05bc84e26d762f6a38d2dcc71e/tests/FastNoiseBenchmark.cpp) · [公开结果](https://auburn.github.io/fastnoise2benchmarking/win64-msvc/) · [Rust 接口](https://docs.rs/fastnoise2/latest/fastnoise2/) | 自研使用整数网格插值及独立河网、洞穴和装饰规则。后续可以原函数为标量基准，批量向量化同一整数插值与哈希，再逐块比较。更换噪声或采样间距属于新生成规则。 |
| Noisium | `c640041` 的 MixIn 绕开 `setBlockState`，直接写 palette storage，同时维护非空气、流体与随机 Tick 计数，原调用继续更新高度图和流体后处理。作者给出的 20–30% 针对 `populateNoise`，仓库附有两份 Spark 采样。 [直接写入](https://github.com/Steveplays28/noisium/blob/c640041c8c932b36753c0ccf43902ac8b0bd252d/common/src/main/java/io/github/steveplays28/noisium/mixin/NoiseChunkGeneratorMixin.java) · [阶段口径](https://github.com/Steveplays28/noisium/blob/c640041c8c932b36753c0ccf43902ac8b0bd252d/docs/NoiseChunkGenerator_populateNoise_optimisation.md) · [对照采样](https://github.com/Steveplays28/noisium/tree/c640041c8c932b36753c0ccf43902ac8b0bd252d/docs/benchmarks) | 引擎已有脱离交互的生成入口。继续省去每体素的世界坐标拆分，基底按本地索引写入。进入世界时依然走现有插入流程，初始化流体层及运行状态。 |
| CoreSwap | `96d01b7` 的 Rust `build.rs` 将密度 JSON 转成专用函数。1.0.29 的作者测试显示独立有界填充池的填充耗时下降 32%，批量吞吐量下降 12.5%。1.0.19-beta 的独立编译器比较同时记录了近零密度翻转和版本覆盖误差。 [代码生成](https://github.com/unknowbug/CoreSwap/blob/96d01b711ddb46453a1c3ab3cab1743442561be5/worldgen-core/build.rs) · [发布测试](https://github.com/unknowbug/CoreSwap/releases) | 将吞吐量和游玩帧时间一起测。对异构或其他精度实现，近零处的浮点误差需要落到区块边界与材质数据做检查。 |
| Pumpkin | `6f6321a` 的噪声路由分独立、依赖和区块态组件，支持 `sample_volume`，基准用 seed 42 测完整区块以及带前置依赖缓存的各阶段。公开客户端负载对比中的世界已预热，冷启动指标是进程创建到 TCP 就绪，2 vCPU 报告 12.9 ms。 [噪声路由](https://github.com/Pumpkin-MC/Pumpkin/blob/6f6321a824462476d958f854b29c11bf005e6993/crates/pumpkin-world/src/generation/noise/router/chunk_noise_router.rs) · [Criterion 基准](https://github.com/Pumpkin-MC/Pumpkin/blob/6f6321a824462476d958f854b29c11bf005e6993/crates/pumpkin-world/benches/chunk_gen.rs) · [公开测量协议](https://docs.pumpkinmc.org/about/benchmarks#tested-builds-active-workload) | 保留独立生成阶段及真实客户端两套口径，首次可游玩取世界帧呈现。 |
| Soulshale | `4f39487` 的编译器展开引用、共用相同缓存节点、分析不变轴并降为指令。生成器共享区域状态和工作缓存，使用固定顺序的精确采样与跨线程回归。其公开 10,201 区块测量含地形、特征、光照、群系，4 核最近三次中位数为 402 区块/秒，1/2 线程为 116/201。 [编译器](https://github.com/hthoene/soulshale/blob/4f39487f30797ee101f21c5b0931ff6c101e9988/crates/soulshale-worldgen/src/density/compile.rs) · [生成器](https://github.com/hthoene/soulshale/blob/4f39487f30797ee101f21c5b0931ff6c101e9988/crates/soulshale-worldgen/src/generator.rs) · [生成设计](https://docs.soulshale.org/how-soulshale-works/world-generation) · [区块基准](https://docs.soulshale.org/benchmarks/chunks) | 对齐垂直页的共享列上下文和邻页复用，验收覆盖线程数、处理顺序和版本。原版全流程与本报告的地表块页有各自的数据边界。 |

## 实现

- 权威驻留生成和后台预览共用一列的 16×16 采样结果，局部空页共享只读空气页。每种地貌继续以相同的哈希、插值与材料条件生成。天光读取驻留数据和流体优先，其次读已生成的预览页，并用经地表与树冠检查的上界跳过上方空气。
- 本机使用 6 个预览工人与 4 个光照和网格工人。预览工人接收包含坐标、版本和树木规则的值对象。玩家附近优先，每次仅允许有限在途任务。网格系统在当前区块及 3×3 水平邻区块准备好后提交网格任务，并在每次派发中一次选出所需数量的候选。预览和网格都有对应的修订检查，过期结果退出队列。游玩时主线程每帧最多以 3 ms 目标预算准备新网格快照，个别单件工作的耗时可能跨过预算。后台工人的在途上限也在进入世界后收紧。
- 正式菜单在初始玩家位置周围 48 格内的目标数据和网格就绪后交还操作。新世界使用生成的出生点，读档使用保存的玩家位置。新世界同时请求半径 512 格内 65 × 65 个水平区块的可复原地表数据，默认可见半径 256 格。远处先准备数据，进入可见范围时生成网格。缓存随会话保留，离开初始区域后跟随视距回收。可编辑的驻留数据、液体与 SQLite 仍走原有权威流程。 [预览工作队列](../engine/client/src/terrain_queue.rs) · [视野与生成依赖](../engine/client/src/mesh.rs) · [菜单入口](../engine/client/src/main.rs)

## 基准与复现

硬件为 Intel Core Ultra 7 255H（16 逻辑处理器），约 32 GiB RAM，NVIDIA GeForce RTX 5060 Laptop GPU（8,151 MiB，驱动 616.56），NVMe SSD，Windows 11 build 26300，平衡电源方案。Rust 1.96.1、x86_64-pc-windows-msvc、Cargo 锁定依赖的默认 Release（`opt-level=3`，无显式跨 crate LTO）。客户端使用 DX12/Mailbox、默认初始窗口 1060 × 680 逻辑像素、60 FPS 帧率限制。每轮是独立新进程和新 SQLite 路径，系统文件缓存沿用桌面正常状态。 [Cargo Release 设置](https://doc.rust-lang.org/cargo/reference/profiles.html#release)

- 独立生成基准在 128、256、512、1024 格生成选定地表页，分别使用 1/4/8/16 个工人，正序和倒序交替。表中每秒区块以水平区块数除以阶段墙钟时间，包含结果摘要计算。范围为正方形，四组分别是 289、1,089、4,225、16,641 个区块。线程累计阶段时间与并行墙钟单独记录。
- 客户端同范围对照等待同一批地表网格页，显式半径属于压力入口，画面保持至多 256 格可见。正式默认档另测 512 格地表数据和 256 格画面网格。首次可游玩时点取首次呈现世界帧，完整时点取目标就绪后的首次呈现。两点均从 `open_world` 入口起算，包含独立进程的图形初始化。菜单已打开时，设备和管线已建成，可单独查看该阶段。
- 线程 CPU 计时使用 `GetThreadTimes` 包装，Windows 调度计数粒度对短阶段有影响。累计墙钟是每次工作区间相加，工人之间会重叠。CPU 占用按 16 个逻辑处理器归一化，平均 CPU 核当量为进程 CPU 时间除以同段墙钟，GPU 占用为该进程最忙引擎的 PDH 采样，显存采用进程专用显存的采样峰值。内存和 GPU 采样从进程启动开始，覆盖完成后的三秒，每约 100 ms 采样。帧时间以相邻成功呈现的间隔计算，后台段与完成后的三秒分开统计。

~~~powershell
cargo build --release --locked -p engine-client
cargo build --release --locked -p engine-core --example worldgen_bench
python -X utf8 tools/pressure/worldgen.py target/worldgen/after
python -X utf8 tools/pressure/worldgen.py target/worldgen/default --mode default
cargo test --workspace --release --locked
~~~

基准脚本使用 Python 的 `psutil`。需要单跑时用 `--mode core|client|default`、`--radii` 和 `--repeats`。每次使用新的输出目录，其中包含各轮日志、资源采样 CSV、JSONL 与核验存档。移动回放可用 `python -X utf8 tools/pressure/run.py target/worldgen/stream-motion --group target --load stream --count 0 --seconds 15`。

复现旧版时在本 worktree 提取 `a044da6`，复用相同资产，从独立源目录编译旧二进制。

~~~powershell
New-Item -ItemType Directory target/worldgen/reference/source -Force | Out-Null
New-Item -ItemType Junction -Path target/worldgen/reference/MC_Pixel_Studio -Target (Resolve-Path ../MC_Pixel_Studio).Path | Out-Null
New-Item -ItemType Junction -Path target/worldgen/reference/references -Target (Resolve-Path ../references).Path | Out-Null
git archive --format=tar -o target/worldgen/reference/before.tar a044da6
tar -xf target/worldgen/reference/before.tar -C target/worldgen/reference/source
$baseline = 'target/worldgen/reference/source/Cargo.toml'
cargo build --manifest-path $baseline --release --locked -p engine-client
cargo build --manifest-path $baseline --release --locked -p engine-core --example worldgen_bench
python -X utf8 tools/pressure/worldgen.py target/worldgen/before --build target/worldgen/reference/source/target/release
~~~

## 实测结果

采样于 2026-12-12 至 13（新加坡时间）。每格取三轮中位数。1024 格基线后两轮与桌面其他编译或客户端活动重叠，保留三轮数据并另外给出首轮时长。优化版一次 1024 格试次提前关闭，已用同参数补测。

**正式默认档**从 5.495 秒降到 **0.839 秒**可游玩，缩短 84.7%。默认地表预生成扩大到 4,225 个水平区块，约为原先 1,089 个目标区块的 3.88 倍。512 格地表缓存和 256 格画面网格全部就绪为 **5.235 秒**。帧间隔 P99 为后台期间 19.05 ms、完成后 18.51 ms。默认档工作集、提交量和专用显存峰值的中位数分别为 911、1,325、463 MiB。三次首帧为 0.860、0.839、0.800 秒，完整为 5.226、5.294、5.235 秒。 [基线逐轮数据](worldgen-results/before.jsonl) · [优化后逐轮数据](worldgen-results/after.jsonl) · [默认档逐轮数据](worldgen-results/default.jsonl)

### 同半径客户端

| 半径（格） | 水平区块 | 目标网格页 | 首帧（秒） | 完整（秒） | 完整流程（区块/秒） | 平均 CPU 核当量 |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 128 | 289 | 767 | 2.046 → 1.057 | 2.046 → 1.057 | 141 → 274 | 1.37 → 1.72 |
| 256 | 1,089 | 2,765 | 5.495 → 1.205 | 5.495 → 3.435 | 198 → 317 | 1.42 → 1.24 |
| 512 | 4,225 | 10,361 | 26.252 → 1.206 | 26.252 → 14.309 | 161 → 295 | 1.34 → 1.12 |
| 1024 | 16,641 | 41,128 | 286.892 → 1.216 | 286.892 → 62.222 | 58 → 267 | 1.09 → 1.08 |

1024 格基线三次完整时间为 263.81、286.89、304.04 秒，优化后为 60.62、62.88、62.22 秒。以首轮旧版单独对照优化后的中位数，完整流程仍提速 4.24 倍。

### 资源峰值与帧时间

| 半径（格） | 工作集（MiB） | 提交量（MiB） | 专用显存（MiB） | CPU 峰值（%） | GPU 最忙引擎峰值（%） | 后台 P95/P99（ms） | 完成后 P99（ms） |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 128 | 687 → 678 | 839 → 832 | 207 → 207 | 16.3 → 23.1 | 10.4 → 12.0 | — / — | 19.23 → 19.32 |
| 256 | 775 → 743 | 1,185 → 1,153 | 463 → 463 | 15.4 → 34.6 | 12.8 → 12.6 | 18.19 / 18.99 | 19.73 → 19.33 |
| 512 | 907 → 939 | 2,093 → 1,972 | 1,231 → 1,231 | 14.5 → 36.7 | 10.5 → 12.5 | 18.20 / 18.86 | 20.16 → 18.64 |
| 1024 | 2,059 → 1,722 | 6,085 → 5,739 | 4,046 → 4,047 | 11.6 → 36.6 | 18.1 → 13.0 | 18.39 / 23.42 | 20.88 → 19.43 |

旧入口在完整网格就绪后才开始呈现游玩帧，因此后台帧时间列为优化后的样本。短到没有两个连续后台呈现的轮次留空。后台帧时间在固定机位且正常推进模拟的条件下测量。

### 独立地表生成吞吐量

| 半径（格） | 1 工人 | 4 工人 | 8 工人 | 16 工人 | 地表方块指纹 |
| ---: | ---: | ---: | ---: | ---: | --- |
| 128 | 1,398 → 2,817 | 5,300 → 10,394 | 9,021 → 16,694 | 12,117 → 20,341 | `3a4448522f59ec3c` |
| 256 | 1,413 → 2,904 | 5,676 → 11,415 | 9,953 → 20,490 | 15,440 → 30,767 | `65feacc6ab7c1766` |
| 512 | 1,442 → 2,990 | 5,846 → 12,073 | 10,604 → 22,154 | 16,499 → 34,725 | `7fdaab5c3772e311` |
| 1024 | 1,431 → 2,925 | 5,743 → 11,361 | 10,748 → 21,397 | 16,310 → 34,777 | `ccf0a872afda819e` |

1024 格单工人测量中，精确地表与树冠包络阶段的累计墙钟为 3.67 → 3.76 秒，累计线程 CPU 时间为 3.70 → 3.97 秒。生成所选纵向页为 7.79 → 1.76 秒，累计 CPU 时间为 7.52 → 1.66 秒。优化后同一列的 256 个内部采样计入包络阶段，并在分页时直接复用。

### 256 格客户端阶段分解

| 阶段 | 累计墙钟（ms） | 累计线程 CPU（ms） |
| --- | ---: | ---: |
| 资源准备 | 18.7 → 17.0 | 15.6 → 15.6 |
| SQLite 打开和读取 | 7.2 → 12.2 | 15.6 → 15.6 |
| 出生点与初始驻留 | 74.7 → 60.8 | 62.5 → 62.5 |
| 首次保存 | 7.3 → 6.6 | 15.6 → 15.6 |
| 设备、窗口与管线初始化 | 616.2 → 600.1 | 515.6 → 484.4 |
| 入场目标计划 | 241.0 → 0.1 | 234.4 → 0.0 |
| 视野变化计划 | 3.6 → 1.4 | 0.0 → 0.0 |
| 地形预览与邻页准备 | 1,153.3 → 600.4 | 1,078.1 → 203.1 |
| 网格输入快照 | 481.7 → 442.4 | 437.5 → 312.5 |
| 直达天光 | 1,973.7 → 39.8 | 1,968.8 → 62.5 |
| 光级传播 | 1,608.2 → 1,575.7 | 500.0 → 1,015.6 |
| 网格生成 | 919.9 → 983.9 | 156.2 → 390.6 |
| GPU 上传提交 | 96.8 → 98.0 | 62.5 → 15.6 |
| 首次地图调查 | 1.3 → 1.1 | 0.0 → 0.0 |

阶段计时覆盖到最后三秒观察期结束，因此也计入该期完成的视野边缘工作。窗口重绘、候选调度扫描和等待队列的时间体现在端到端时间里。直达天光的下降对应消除重复生成，光级传播仍使用相同光照规则。线程 CPU 计数粒度较粗，短任务阶段结合累计墙钟和端到端判断。

## 正确性与游玩回归

- 全工作区 **597 项 Release 测试通过**。四种种子对生成器 v1–v17 建立历史指纹，涵盖负坐标、世界边缘、深层矿洞、地表和树冠，以及默认、稀疏和已固化的树密度。测试逐页比较单页生成与共享列上下文。48 组同半径、同线程数的前后对照均得到相同地表方块指纹，覆盖正反顺序及 1、4、8、16 个线程。
- 27 份基准数据库通过 SQLite 完整性检查，初始世界元数据和方块页记录一致。保存中的生成器版本继续决定旧世界外延使用的规则。
- 固定种子 1122 的 DX12 固定机位截图对照覆盖 1855 × 1190 像素。逐像素比较有 0 个差异像素。地貌、光照、水面和植被通过同一捕获入口验证。
- 另用已有 4 GiB 流式移动回放验证 v1 存档，两版各一轮。预热 15 秒后采样 15 秒，呈现间隔 P99 为 6.70 → 6.62 ms。回放保留 256 格视距、512 格网格准备范围与 DX12 FIFO，两版终态均通过存档重开，重开状态一致。采样段两版的网格入队均为 0，进程提交峰值从 2,830.1 MiB 增至 3,045.0 MiB。 [移动对照数据](worldgen-results/stream-motion.json)
- v13 生态示例在基线和优化版均于冬季降雪断言停止，两次均读到 `Clear`，断言预期 `Snow`。断言前各产出的 15 份 SQLite 存档逐字段一致。 [正确性核验](worldgen-results/verification.json) · [原有生态回放入口](../engine/store/examples/world_ecology_replay.rs)

## 下一步性能方向

- 光级传播和 46³ 输入拼装适合在固定种子、固定编辑边界上继续分解。优先试验有界暂存池，按工人复用光级、传播队列与输入缓冲，再以固定帧、编辑后光照和端到端快转的结果验收。
- 多区块区域上下文可继续共享噪声格点、树木锚点和洞矿候选，以单线程精确实现为基准。测得大量同材质页时，可以试验同值页共享和批量填充，兼查生成、存档编码、编辑首次写入的成本。正式运行可以用近期帧时反馈调节后台在途数量和上传预算。
- 现有整数插值可在相同舍入顺序下做 SIMD 批采样；改用稀疏三维密度场需要单独评估洞穴闭合、矿层连续性、河岸和生态分布。若项目引入可扩展的密度节点，再对图融合、定常子图折叠与编译器缓存做对照。
- GPU Compute 的可行性取决于纯生成阶段比例、首次内核编译与 CPU↔GPU 传输代价。河网的平方根及阈值舍入是边界敏感点。候选实现先用离线 CPU/GPU 逐块比对和跨设备边界测试；能产生差异的后端需要独立且持久化的生成规则版本，整世界按同一后端语义生成。
- 首次 SQLite 事务在实测关键路径上的占比很小，当前事务提供新世界可重开的验收点。扩大持久化预生成任务时，再衡量分批提交、队列回压和断点恢复的收益。
