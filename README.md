# Native Sandbox

原生沙盒生存游戏。玩家从石器营地起步，在同一个世界发展农耕、水力、仓储与热工，完成工业化准备后进入匠作交接。厨房是独立选做章节。

## 生存试玩版

Windows x64，支持 DX12 或 Vulkan。将 `NativeSandbox-Playtest-win-x64.zip` 完整解压到可写目录，双击 `Start.cmd`。新世界可以指定种子，留空则随机。旧存档保留原有的地形生成规则。要体验完整的农机科研和厨房调料种源，请新建世界。

| 默认操作 | 功能 |
|---|---|
| WASD、空格 | 移动和跳跃 |
| 左键、右键 | 采集和交互 |
| E、B | 物品栏与已装备背包 |
| L | 主动查阅任务书 |
| R、U | 在图鉴中查获取与用途 |
| M、Tab | 地图与环境状态 |
| F5、Esc | 保存与暂停菜单 |

试玩版的存档在 `worlds/demo/`，画面和按键配置在 `worlds/demo-video.json`。项目工作区的统一入口是根目录下的 `试玩版/Start.cmd`，实际程序与存档分开更新。

## 本轮可玩范围

- **石器营地**　首次驯养、空窑定型和首件陶器冷却可取后开放农耕章。
- **农耕与科研**　高级工作台连接生产支线，纸笔与农作台引出农业研究。任务图提供指引，真实工单按设备、材料和研究成果判断。
- **石框储物箱**　高级工作台顶排放 3 份木材，下两排用 5 块粗砌石围出凹形。单箱 4 行共 36 格，箱顶留空。用石镐拆箱会掉出内容物。粮食储备只统计储粮柜和带盖大陶罐。
- **玻璃器皿**　高级台用耐热砖泥和筛过的砂做四联湿模。干模可单独快烧，也可和装玻璃料坩埚一起放入带动力风箱的大陶窑。每副出四件，取完返坩埚。打开调料架，拿一个空玻璃瓶左击液体调料可装瓶，同种最多 16 份。
- **工业化准备**　柜罐同时储备 64 份净粮，收获本茬受灌的成熟作物，取出水磨粗麦粉、大陶窑成品和大炭坑木炭。五项可按任意顺序完成。目前匠作时代开放交接页。
- **厨房**　双格厨台连接专用厨具。日常制作按实物匹配，食谱可查询原料来源。每座灶与烤炉独立计时，原木燃烧 150 秒，木炭 300 秒。另有完美挑战、名菜陈列与宴席。31 道名菜都能分两次吃，餐桌和手持随实际份量变化。寿司取走一半后，余下三只保留摆盘顺序。

## 开发与验证

仓库以 `development/` 为根，包含 Rust 工作区、引擎源码、工具和测试。桌面客户端在构建时读取同级目录 `MC_Pixel_Studio/assets/`，本机参考资源位于 `references/`。共享资产、参考资源、策划手册、玩家存档与试玩二进制均单独维护。仅克隆本仓库无法完整构建客户端。

按 `rust-toolchain.toml` 和 `Cargo.lock` 准备工具链。以下命令在仓库根目录执行。

```powershell
cargo test --locked -p engine-core -p engine-store
cargo test --workspace --release --locked
cargo run --locked --release -p engine-client
pwsh -NoProfile -File ../MC_Pixel_Studio/tools/package-engine.ps1 -Workspace . -Mode Playtest
```

工作室入口调用 [打包脚本](tools/package-p2.ps1)，校验物品外观并附上第三方许可。发布前验证新包，再由主线工作区的 [发布脚本](tools/publish-playtest.ps1) 切换统一入口。

[开发与发布指南](DEVELOPMENT.md) · [协作约定](AGENTS.md) · [历次开发与验收](DEVELOPMENT_HISTORY.md) · [性能验收](docs/performance-integration.md)
