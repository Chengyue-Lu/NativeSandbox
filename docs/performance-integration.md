# 冷启动与运行性能联合验收

请核对并合并 `codex/performance-delivery`。交付版已纳入主线的农耕更新 `185e32d` 和入场修复 `72aa7ef`，包含冷启动 `06365fa`、运行性能 `d4bea3e` 及原联合候选 `a3d4062`。

## 交付复验

- 交付代码 `e6579d9` 适配主线新增的入场目标检查。相邻列决定的下层网格在异步生成时加入派工集合。入场完成后重新计算预览范围，释放仅入场需要的页。种子 1122、区块 `[-9, 15]` 的回归覆盖入队和释放。 [回归](../engine/client/src/mesh.rs#L6949)
- 格式检查和全工作区 629 项 Release 测试通过。默认 DX12 冷启动复验一轮，首个可游玩帧 0.856 秒，完整准备 5.532 秒，地形列 4,225 个。SQLite 重开得到 Tick 0、90 个驻留分段。交付工作区原始记录位于 `artifacts/runs/perf-delivery/entry.log` 和 `cold-entry/results.jsonl`。
- 农耕更新合入后的 `891ba28` 已跑通生态回放。此后引擎代码仅调整客户端网格。构建报告 `sandbox:wood_fence/world_texture` 尚无槽位，另一个反馈分支 `399a669` 涉及这项接入。

## 原联合基准

以下数据以 `1895f38` 为主线对照。引擎联测点为 `78d0522`，随后 `4420b61` 修正生态回放的采样时点。数据见[联合验收结果](performance-integration-results.json)，独立专项的先前 A/B 分别保存在[冷启动报告](worldgen-performance.md)和[运行性能报告](runtime-performance.md)。

## 主开发核对范围

| 交接点 | 解决方式 | 代码入口 |
| --- | --- | --- |
| 主线的河床和落沙与后台预览 | 共享地形列计算最低湿润河床，入场目标和常规预览各自保留所需的网格页。保留主线的水层检查，并在快照中去掉由实例绘制的下落沙块。 | [地形包络](../engine/core/src/terrain/geology.rs#L706) · [预览目标](../engine/client/src/mesh.rs#L48) · [网格输入](../engine/client/src/mesh.rs#L921) |
| 首帧与持续运行 | 默认菜单在近区 48 格目标就绪后开放操作。新世界继续准备半径 512 格的数据，默认画面半径 256 格。后台返回分段时刷新可见透明几何的版本，相机移动会重排索引。 | [进入世界](../engine/client/src/main.rs#L912) · [地形队列](../engine/client/src/terrain_queue.rs#L50) · [透明批次](../engine/client/src/render.rs#L89) |
| 光照与测量 | 天光优先读取驻留页和流体，随后用缓存地形。光照传播使用注册表查表。两个基准共用一处传播计时，运行分析另记 job 排队、执行和接收等待。冷启动和世界内回放分别运行。 | [天光](../engine/core/src/lighting.rs) · [网格计时](../engine/client/src/mesh.rs#L1264) · [GPU 读回](../engine/client/src/gpu_profile.rs#L62) |
| 游戏状态与回放 | 主线的重叠清理和角色接触继续在相同的 Tick 阶段执行。回放专用的信号开关复用原生状态更新。分配计数使用单独的 Cargo feature。 | [权威推进](../engine/core/src/game.rs#L1080) · [信号更新](../engine/core/src/survival.rs#L5444) · [回放](../engine/client/src/profile.rs) |

## 2026-12-13 联合结果

Windows 11 Build 26300，Core Ultra 7 255H，RTX 5060 Laptop GPU，驱动 32.0.16.1656，Rust 1.96.1。格式检查和全工作区锁定依赖 Release 测试通过，共 617 项。包括生成器 v1–v17 历史指纹、深河床异步送达与视野变化、旧网格淘汰、半透明等深顺序、玩家碰撞、信号跨页和存档回滚。

**冷启动。** 用种子 1122 在 DX12 创建三个 T0 新世界，60 FPS 上限。首个可游玩帧分别为 874、819、873 ms，中位数 873 ms。完整准备中位数为 5.633 秒，包括 4,225 个地形列及默认画面范围网格。后台和就绪后呈现间隔 P99 的三轮中位数分别为 19.41 和 18.50 ms。三份存档重开通过，初始 Tick、元数据和 90 个驻留分段与同种子夹具一致。

**地形。** 主线新增的深河床扩大了部分区块的网格范围，因而本次重新采集主线指纹。比较 `1895f38` 的逐页生成路径（4 工人、正序）和集成版的共享列路径（1 和 8 工人、正序与逆序），共 16 组的种子、出生列、水平列数、页数和指纹均相符。

| 半径（格） | 水平列数 | 地表页数 | 双方地表指纹 |
| ---: | ---: | ---: | --- |
| 128 | 289 | 750 | `c4fa09699e536485` |
| 256 | 1,089 | 2,796 | `cd034bdfda26ec66` |
| 512 | 4,225 | 10,706 | `261427647d73f5e2` |
| 1,024 | 16,641 | 42,370 | `653d6c0d41dab5a0` |

**画面与存档。** 主线和集成版使用相同 26.3 资源、1855×1190 画面和 Tick 0 相机，自然世界半径 4 分段和玻璃建筑半径 12 分段的 PNG 分别逐字节一致。两版另以 60 FPS FIFO 运行相同输入 400 Tick，分别比对自然移动（256 分段）和高频改块（5,244 分段）。SQLite 完整性检查、Rust 重开、世界元数据和按坐标排序的分段对照均通过。改块终态有 31,248 份铁矿和 752 份铁锭。

**生态回放。** 旧版 `world_ecology_replay` 在主线和集成版都因冬季采样只看到晴天而中止，之前的 15 份数据库一致。实际天气按半天更新，原回放每天只采一次。用相同的半天间隔在两版上重跑，保留原有降雪及融雪断言，27 份数据库的逻辑内容和 `verified.json` 均一致，春季积雪格从 314 降至 43。 [采样修正](../engine/store/examples/world_ecology_replay.rs#L68)

**运行回放。** 这组短测用于核对联合构建的功能与数据采集。固定 1600×1000、26.3 资源、平滑光照，每组预热 15 秒。表中 DX12 FIFO 各运行一次 15 秒，上限 120 FPS。

| 场景 | 平均 FPS | 帧 P99（ms） | Tick P99（ms） | 复核结果 |
| --- | ---: | ---: | ---: | --- |
| 玻璃建筑 | 116.1 | 9.31 | 0.027 | 1,742 个有透明面的帧均复用已上传几何 |
| 自然世界 | 115.5 | 9.65 | 0.232 | 1,733 个透明帧均复用几何，存档可重开 |
| 高频改块 | 115.3 | 10.00 | 0.671 | 持续收到光照与网格样本，矿石与铁锭合计 32,000 |
| 信号 | 114.2 | 11.22 | 0.341 | 已供电的导线 3,072 格、执行器 256 个 |

移动玻璃建筑使用 DX12 Immediate 采样 10 秒，帧 P99 为 2.13 ms。Vulkan FIFO 复查玻璃场 5 秒，取得 581 条 GPU 记录。独立分配器构建复查改块负载并记录 5 秒采样。长期稳定性和性能增益仍以各自专项给出的配置、轮数和数据为准。同步保存和资源重载的停顿、统一后台预算仍是后续工作。

## 复核命令

在本分支对应检出目录运行，输出目录需为新路径。默认冷启动以新世界启动，运行压测以同一批夹具的独立副本启动。脚本依赖 Windows、Python、psutil 和项目共享资源。

~~~powershell
git merge-base --is-ancestor 06365fa HEAD
git merge-base --is-ancestor d4bea3e HEAD
git diff --check main...HEAD
cargo fmt -p engine-core -p engine-store -p engine-client -p p0-lab --check
cargo test --workspace --release --locked
cargo build --release --locked -p engine-client -p engine-core -p engine-store --bin engine-client --example baseline --example worldgen_bench --example world_ecology_replay
python -X utf8 tools/pressure/worldgen.py target/review/cold --mode default --repeats 3
python -X utf8 tools/pressure/worldgen.py target/review/columns --mode core --radii 128 256 512 1024 --threads 1 8 --repeats 2
python -X utf8 tools/pressure/runtime.py target/review/runtime --case construction --case natural --case edits --case signals --trials 1 --mode capped --seconds 15 --gpu
python -X utf8 tools/pressure/runtime.py target/review/motion --case construction-motion --mode uncapped --trials 1 --seconds 10 --gpu
python -X utf8 tools/pressure/runtime.py target/review/vulkan --case construction --backend vulkan --mode capped --trials 1 --seconds 5 --gpu
& .\target\release\examples\world_ecology_replay.exe target/review/ecology
~~~

需要复现主线地形对照时，在本检出目录下将 `1895f38` 归档解到独立的 `target` 子目录，按[冷启动说明](worldgen-performance.md#基准与复现)连接同一组资产。对照侧仅从 `a044da6` 取 `Cargo.lock`、两份引擎包清单 `engine/core/Cargo.toml`、`engine/client/Cargo.toml` 和 `engine/core/examples/worldgen_bench.rs`，编译后用 `worldgen.py --build <参考版的 target/release> --mode core --threads 4 --repeats 1` 复测。生态对照两侧使用 `4420b61` 的同一份回放入口。

原联合验收现场文件在 `codex/performance-integration` 工作区 `artifacts/runs/performance-integration/`，包括 `tests-final.log`、`cold/`、`cross-check.json`、`runtime/` 和 `eco-half-merged/`。主开发可用 `git diff --stat main...codex/performance-delivery` 复核。若主线仍指向 `72aa7ef`，可在主开发目录执行 `git merge --ff-only codex/performance-delivery`。
