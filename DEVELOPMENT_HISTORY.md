# 历次开发与验收记录

此页保留至 `fc708bb` 的开发说明，供查找旧实验、复现命令和版本沿革。各段落中的“当前”、下载文件名和试玩结论以记录当时为准。最新入口、构建要求和发布流程见 [README](README.md) 与 [开发指南](DEVELOPMENT.md)。

开发入口为 `F:\Minecraft New\development`。本工作区从 [V0.2.1 实施计划](../mc_native_plan_v0.2/delivery/implementation_plan_v0.2.1.md) 的 P0 / WP02 开始。

新工作窗口先读 [开发指南](DEVELOPMENT.md) 和 [协作约定](AGENTS.md)，按同一套 worktree、命令行验收和字体流程开展工作。

当前试玩从 [Start.cmd](../试玩版/Start.cmd) 进入同一世界，依次开放石器、农耕与匠作交接。详见 [T1 农耕任务书与生存回放](#t1-农耕任务书与生存回放)。

### 厨房试玩候选

在高级工作台制双格厨台，两格下方都要有支撑。相连的台面可承载厨房切配板等器具。右键厨台顶面查菜谱、备料和出餐。把材料从背包点入右侧暂存、调味或餐具栏。右键设备可查看其独立工序，任一方块断开时按实际结构重算接入。

在普通台装订食谱后放副手。打开后可以按菜名、材料或厨具筛选，选择份数并送到厨台。在厨台先练对应技法，再试制三道名菜。翻面与刷酱可在按键设置里分别改绑。原有营地锅具、分切板与砖炉照常供基础食物和备料。 [厨师章开发计划](../mc_native_plan_v0.2/delivery/chef_development_plan.md)

### T0 石器开局原型

开局可以用小石刀将一份皮革切成四条，两条皮革和一份草绳编成皮革筛网。另用三块木材和两根木棍制筛架，放在实心支撑上，持筛网右键安装。持沙砾对准筛架按住右键，每 1.8 秒处理一份，固定出四个小石头，另有 10% 概率出燧石。持沙子或砂土筛出细砂，用于窑体可塑土坯和掺料。持原黏土筛出净黏土，用于塑器坯。每份筛分 1.5 秒。用燧石和小石头制燧石引火器，可点火 64 次。入门引火具可点火 8 次。

打开 Release 客户端，世界列表按最近保存时间排序。单击选择，双击或按 Enter 进入；存档较多时可在列表中滚轮翻页。新建世界可输入名称和种子，种子支持数字或文字，留空随机。可用按钮或 F2 重命名，名称保存在存档内。「删除世界」会显示所选名称并二次确认，点击「永久删除」后无法恢复。加载页在出生点周围 48 格内的地表、水面和植被网格就绪后交还操作。新世界在后台预生成周围 512 格内的地表数据，试玩默认视距为 16 个分段，即 256 格。存档写在 `worlds/demo`。按 **Esc** 暂停。设置里用滑条调整视距、帧率上限和界面大小（特小、小、正常、大）。还可切换平滑光照或保存并返回主界面。拖动时窗口跟随系统尺寸，停稳后收至 16∶10 至 16∶9。最大化使用系统工作区。画面设置可开启当前屏幕的无边框全屏。E 打开物品栏，B 快捷打开已装备的棉布背包，未装备时打开物品栏。**F5** 保存。开发菜单和实验场使用 `--developer-menu`。当前 Windows 试玩版从项目根目录的 [试玩版/Start.cmd](../试玩版/Start.cmd) 启动。试玩存档以该目录为根，版本更新后继续从同一入口启动。

在暂停菜单选择「设置 → 按键绑定」，同一页用「移动」「交互与物品」「界面与视角」三组标题分隔，可滚动浏览。点一行再按新键，改动即时生效，存入客户端设置。重叠会提示原操作。Esc 取消本次改键，底部可恢复默认。游戏里的挖掘和使用可绑定鼠标或键盘。界面的鼠标选取、Shift 快速转移和 Esc 返回沿用各自的快捷操作。

T0 从自养家畜取皮。用食物或草绳引回成年动物并关门，首次喂食登记驯养。同圈有可用的食槽、水槽和两只已驯养的同种成体时，每 60 秒按 20% 概率配对。食水充足的养育、育成与产后冷却各为 5 分钟。对准自养成体持石屠刀按住右键 3 秒，空手抱起胴体挂到两格高的木架钩。对准架上胴体持刀按住右键 3 秒，一次掉出全部分切产物。牛产两份皮革，羊和猪各产一份。两份皮革加一份草绳可在随身 2×2 或工作台无序制作种子袋。主手持袋右键打开，上面 18 格只收种子，下面同时显示背包和快捷栏。三组格位沿用玩家背包的槽位尺寸和列距。可用 Shift 点击快速存取，移动种批保留数量、品系与亲本。种子可长期保存。

工作台和陶窑沿用随身背包的 16×16 物品框、18×18 槽框和步距，数量锚在图标右下，工具耐久条随图标计算。工作台上部居中摆放 3×3 合成格，右侧是箭头和产物。窑的操作和状态文字缩小一档。

1. 徒手打草丛或蕨取纤维。保留草方块并留空，原处约两至三分钟再生。打叶取对应树种的木棍及叶片，按 Shift 可查看木棍的来源，挖沙或沙砾找小石头。当前最多连续采三格树叶得一根木棍，沙砾三格或沙五格保底一颗小石头。
2. 在任意两格放植物纤维可编草绳。拿到工具后，一份树皮配一件小石工具或小石刀可加工成两份植物纤维，用时 2 秒，扣一点工具耐久。在 2×2 内任意排列小石头、木棍、草绳，取小石工具。
3. 持小石工具砍树，拾取原木并放在地上。右键去皮需 2 秒，树皮从操作面掉出。再右键需 4 秒原地雕成工作台。另一段去皮木和小石工具或石斧放入任意两个格子，2 秒制成四块同树种木材。一块木材与小石工具或石斧并排，2 秒可加工成两根同树种木棍。随身合成格和工作台都可加工，完工扣一点工具耐久。
4. 随身 2×2 和工作台 3×3 共用配方和计时。放得下的配方两边都能做。左键点产物下单一份，Shift 点击提交可做的批数。成品待取时再次点产物槽，右键取消剩余批次。当前批次的进度填入输入与产物之间的箭头。完工后可直接取放剩余材料和工具，主产物仍留在取物格。树皮等副产物完工时入包，背包放不下的部分落在工位旁。格子正常配方参照 [T0 变更清单](../mc_native_plan_v0.2/gameplay/t0_changes.md#石器配方与用法)。石锄完成后用实际种子播种，首次成功放置作物会存档。
5. 小石刀配去皮木段可雕两个木杯，配木材可雕一个木碗。用空杯在岸边取水，再把泥、筛过的砂和杯中水分别放入任意合成格，制两块可塑土坯并返还空杯。一份筛净黏土做罐坯。两份筛净黏土加一份细砂做锅坯。
6. 把陶坯放在有支撑的地面晾干。准星可查看进度，直接淋雨时暂停。候选晾干时间为陶罐两分钟、陶锅三分钟。收起后保留当时进度，可换址继续晾。
7. 备 12 块可塑土坯。用 1 块可塑土坯与 1 块木材并排制陶窑芯。三层前排左右各放一块土坯，正中从下到上依次放土坯、窑芯、土坯。三层后排只放正中一列土坯。对准窑芯正面右键打开面板。阴干变色后装入一块木炭和一份引火物，关面板后持火钻对准窑芯点火。燃烧时窑芯发光，第一次烧成用于定型窑壳。凑齐 12 格后显示整机，拆下窑壁可见原构件。详细工序见任务书和图鉴。
8. 窑体定型且冷却后，装入干坯和一份引火物。每件陶器用一块木炭。窑口左键整组取放、右键取半组或放一件，Shift 点击按容量在窑口和背包间转移，数字键与快捷栏调换。停火并冷却后，可取消正式炉次并取回坯料。冷却到可取后从成品格领取。按 L 查阅播种和陶器成果。
9. 手持三根木棍在有支撑的地面右键堆柴，加入一份引火物，用引火具点燃。树皮、叶片和干草均可引火。手持烤架蹲下右键安装，取空后空手蹲下右键架面可拆。朝火堆底部蹲下右键可收回剩余完整燃料。右键将杯装生水直接放在烤架上，烧 18 秒后空手右键取杯。烤架一次放一杯水或一份食材，鸡蛋、鱼、肉和马铃薯烤制需 25 秒。准星蓝条显示工序进度，点燃起灰烟，水开后冒白汽。木棍、原木和木炭分别可燃烧 10、150、300 秒。
10. 工作台用 `棍棍棍 / ·绳·` 做木支架。先在火堆安装支架，再挂陶锅。往锅里倒入两至四份生水，烧 14 秒可煮熟，放入麦粒、大豆或稻米可做粥，出锅用木碗盛取。空杯和水袋可以从锅取水，四份可装满一个普通水袋。小陶罐有九格，储粮或自动腌制，挖取后保留内容物。持装水的杯或水袋时按 **Delete** 可倒水，也可空手对准地上的水杯倒水。按键可改绑，Shift＋右键仍用于放杯。空手右键可卸下空锅或支架。需要手动熄火时，用左键敲一下火堆。
11. 工作台用 `干干干 / 板干板` 做草床。找两格有支撑的平地放置，右键看预定起床时刻，选择时世界暂停。鼠标可选睡 2、4、6 小时或退出。两小时缓解初步疲劳，四小时清除重度疲劳，完整睡六小时额外获得六小时的挖掘加成。三档睡眠都用现实 5 秒，按所选游戏时长推进作物、工位与世界时钟。黑屏进度条按现实时间增长，睡眠期间免受伤害，可点「立即起床」。**Esc** 打开暂停菜单。按 **Tab** 可常驻显示左上方的状态与体感温度，小地图仍在右上。
12. 挖一格四壁和底部都是土的浅坑，持原木对坑底右键装入 1–4 段，再加一份引火物。火钻点燃后手持泥土右键覆土。冷却后空手取回盖土，再收取木炭。
13. 工作台用筛净黏土和细砂制两块砖湿坯，晾干后每窑可装一至四块砖坯，成品按实装数量结算。一块木炭可烧至多四块同类砖。普通砖坯达温后保温 90 秒，高温砖坯达高温档后保温 140 秒。低于温档暂停，重达温档续算，升温与冷却另计。冷窑里可取回未用的燃料、引火物和点火前装入的坯件。窑壁破损时先等窑体冷却，再补可塑土坯。修补面阴干后装一块木炭和一份引火物局部干烧。修补面冷却后，重新点火可继续原批次。
14. 持种右键已耕地即可播种，悬停先看中英名称，按住 Shift 查品系和记录。实际采收后可以查看该品系已经观察到的产量。双格农作台可查看观察记录、开始或继续研究。准星对准任一半桌面时，顶部说明农作台的科研用途，工作时另显示当前课题与剩余时间。厨台用于配餐和备坯。见 [T1 工位说明](../mc_native_plan_v0.2/gameplay/t1_roadmap.md#农作台厨台与纸笔)。
15. 工作台用 `·石· / ·绳· / ·棍棍` 制石尖鱼叉，拿在正手对准天然鱼右键。用 `板板· / 绳··` 制分切板。放下分切板，右键放一份整鱼或带骨羊肉，空手可取回原料，持小石刀可完成分切。鱼肉与卷心菜加一杯水可在陶锅里做鱼汤，用空木碗盛出。
16. 工作台按「棍板棍／棍板棍」做三段木栅栏，按「板棍板／板棍板」做圈门。牛羊可用植物纤维或干草引诱，猪可用野果或根菜，鸡可用种子。草绳右键套住陆生动物。右键栅栏可系绳，空手对动物右键或对系绳的栅栏右键可解开收回。开门后整格可通行，仍可对准门扇关门。关门时，重叠的玩家和动物移到能容身的位置。四周没有空位时，门保持原状。动物在圈外失去引诱后会优先返回原活动区，引入圈后关门可登记新活动区。进圈喂食后即可驯养。屠刀配方是「石石／绳棍」，木架钩配方是「板绳板／棍空棍／板板板」。木架占两格高，手持胴体对准上半右键挂上。 食槽用「板空板／板板板」，水槽上排中间加草绳，木提桶用「板空板／空板空」。牛羊用四份干草和一根草绳扎成的干草捆，鸡用小麦或米，猪用马铃薯或胡萝卜。将双槽放进闭合圈舍，槽的长边朝向放置者。木提桶从水源装水后向水槽倒入。每只家畜每分钟耗 1 水点和 1 饲料点，一满提桶或一干草捆各为 100 点。槽可装四份，空余至少半份才接受整份补给。驯养动物会在圈内走动、停留，或到可达槽边低头进食。对准槽按 Shift 查看缺水或缺料。工作台将一份干草夹在两块木材之间做鸡窝。放进有水和谷物的闭合鸡圈，成年鸡每累计两分钟正常供给可产一枚蛋。每窝留一枚，右键收取。鸡蛋和繁殖幼体分别计时。
17. 按 **M** 打开地图，在已探索处右键添加有名字的标记，可写一条短备注。可用鼠标选择名称、备注、保存和取消。点击列表可定位、编辑或删除标记。两张地图共用探索记录、标记和动物图标。已探明地面上的活动动物显示在当前位置，驯养动物有暖色描边。完成首次驯养、首窑干烧定型和首件陶器后，在「T1 农耕」页可定位已种下的第一块田。
18. 把石锤和整石并排下单，得到两颗小石头。把石凿与整石并排下单可做石路标，放置时箭头朝玩家面向的四向之一。整粒小麦可进陶锅煮麦粥，也可放进食槽喂鸡。已有粗麦粉可放上火堆的烤架，加入一杯熟水，熟成后空手取麦饼。旧存档的石臼可拆除，取回在制原料和已磨好的粉。

T1 的砖砌大炭坑用三块烧成砖和一整块石料制炉门，另用十七块烧成砖砌炉床、围壁和覆顶。按炉门图鉴的整机或分层图摆放。炉门朝外并留一格净空，查准星提示确认成型。正面装一至十六段原木和一份引火物，用引火具点燃，空手右键封门。达到炭化温档后，保温时间为 120 秒加每段 30 秒。冷却后空手开门，再取木炭。每段原木产一份炭，炉门和砖壳可继续使用。

大陶窑可用 T0 小窑的成品另址建造。核心用两块普通烧成砖和一块整石制作。首座窑外围需二十块普通砖，受热面需四块高温砖。按图鉴留出中央窑室、正上的烟道及窑口净空。短窑自然通风可烧八块砖坯，冷窑接长并移烟道后可烧十二块。窑口显示窑室装位和当前可烧成量。装已阴干的陶坯或干砖坯，烧制冷却后按实际装入量取成品。

一整石与石凿竖排可刻四联石模。手拌普通或耐热砖泥后，从放下的石模逐腔装入同种泥料。满模避雨晾干约 180 秒，空手脱模留空模并领取四块干坯。也可打破带走湿模，投入低温烘干炉，加入一段原木、引火料后点火。达温后自然通风约 60 秒干透，水轮带木风箱满供时约 30 秒，冷却后取四坯与空模。砖种随材料和存档保存，耐热坯须用木炭烧制。

T0 暂无铁矿熔炼配方。铁矿石仍可采集，熔炉不会为这条配方引燃新燃料，图鉴也不再列出这条用途。

按 **L** 打开任务书。「开始」章介绍开局、生存指标和当前状态。点击卡片阅读，再点击「标记已读」记进度。打开背包后，状态图标并排显示在背包下方，悬停可查看名称与剩余时间。左栏可切到「T0 石器时代」和「农业」。时代专属的石器收集、营火、烤架、制炭等内容在 T0 图内作为支线。小石工具是首张行动卡，完成实际前序后展开主路和支线。提前做过的成果在卡片揭示时补记。拖动空白处移动，滚轮缩放，「全图」适配已揭示任务。点任务打开居中详情，查看操作指引与完成条件。点外侧或按 Esc 回到原来的图上位置。**B** 收藏，**V** 筛选收藏，**Esc** 返回。任务详情可点击相关物品图标打开图鉴，悬停时也可按 R 查获取方式、按 U 查用途。关闭图鉴会回到原任务。金边方角、蓝边圆角和绿边切角分别表示主线必做、选做和毕业任务。闭合圈舍完成首次驯养、首窑干烧定型、首件陶器冷却可取三项齐备后，「T1 农耕」自动显示。初耕与初收记在 T0 图。跨时代的「农业」章可查 16 种作物、定位采到的野生种源，并查看七项农业成就。每项进度首次完成时，游戏右上方滑入带物品图标和任务名的提示卡。同一刻完成多项时依次显示。

四块木材能做一个 9 格滑盖木盒。可徒手拆除，用斧更快。拆除会掉落盒子和内容物。普通种子和选育种批可长期存放，移动后保留品系和亲本。可食用的收成另按鲜度结算。开局发 3 块压缩饼干，每块补满饱食度、饱和度、水分及四项营养。清醒时每 6 个游戏小时各项营养下降 1 点。按 Shift 悬停食物可查当前补给量与偏食影响。任务书「开始 → 生存指标」可查看四项储备、当前最低项和健康度。

工作台用 3 块木材、4 根木棍和 2 份草绳制作折叠木棚。对平地顶面右键展开 4×4×3 的临时屋顶，空手右键木棚任一部分可收回。棚顶挡雨。普通实心方块和栅栏可从水底或水中侧面放入水源格。

地表降水从游戏首个经过的正午开始，每半个游戏日判定一次。晴天保护期过后，每次有 1/4 的降水概率。普通雨持续半个游戏日，少见的雷雨持续一个游戏日，两者结束后都有一个半游戏日的晴天。雨滴出现在露天列，进入屋檐可避雨，淋雨会湿漉。白桦叶沿用橡树叶的分布与透明度，色调单独处理。

背包右侧点物品，左侧显示「获取方式」。查询宽度随横向空间增长，上限取高度约 46%。指向背包、目录、图鉴里的物品，或对准石器世界中的工位，按 **R** 查获取或搭建、**U** 查用途。详情里点击材料或关联工位继续查，返回时恢复上一条的页签和滚动位置。 [图鉴交互](../mc_native_plan_v0.2/gameplay/M12_ux_tools.md#工位聚合查询与配方填充)

打开工作台、高级工作台或水力石磨时，左侧列出当前工位的用途，条目默认折叠。右侧可搜索物品。随身格和工作台共用「合成」列表。每个方案只生成一次，按产物命名，详情展示原料、产量和放得下该方案的最小格形。相同工序的不同木料收进同一张卡。「填充配方」尝试把当前工位支持的一份材料填入格子，玩家按正常流程确认制作。缺料、没有空间退还原格材料或存在未结束工单时，填充请求整体失败。火堆、烤架和陶锅页可切换查看，烤制组从实际烹饪映射生成，按耗时分排。

与统一木材规则联合验收时，T0 目录仅列一种加工后的木材，搜「木板」也能找到它。图鉴填格后实际制作橡木柄和白桦柄石斧，逐一核对成品来源和最大耐久。全工作区 368 项测试通过，DX12 核对了木材获取页及展开、折叠操作。 [木材与图鉴验收](../mc_native_plan_v0.2/gameplay/t0_changes.md#木作材料与图鉴验收)

T0 工作台的「获取方式」将两种去皮木段列为同一张「雕制工作台」卡的可替代材料。砍木和原地去皮也各用一张卡。原地去皮按树种显示对应的去皮木段，共用的树皮产物只标一次。 [原地木作图鉴](../mc_native_plan_v0.2/gameplay/M12_ux_tools.md#工位聚合查询与配方填充)

陶窑图鉴把陶罐和陶锅归进「烧制陶器」，普通砖和高温砖归进「烧制砖块」。展开后按坯料和产物列出用炭量、温档与保温时长。树皮、叶片和干草在引火场合统一列为「引火物」。窑壁定型、修补窑壁和火堆各有一张工序卡。

以 `6f81894` 含最新肉类的规则验收。`cargo test --workspace --locked --quiet` 通过 359 项。DX12 用隔离窗口直接输入打开实际工作台并填入石斧配方，保存回读五个格位及背包扣量，工单尚未开始。同一验收对准火堆与烤架打开用途组，展开后看到十项共用一条 25 秒用时。 [填格实拍](artifacts/runs/station-guide-ce8eaad/workbench-filled.png) · [烤架实拍](artifacts/runs/station-guide-ce8eaad/rack-grouped.png) · [核对记录](artifacts/runs/station-guide-ce8eaad/verified.json)

以 `330dd00` 核对了 T0 格位、木作、农作台、石材、火堆、炭坑、分切和制陶规则。首窑查询依次显示阴干、干烧与冷却，器坯烧制显示有效保温与可取条件。补壁、陶罐存取水、盖土和饮食后的容器返还有各自条目。工作台配方从实际格位生成，特别说明附在少数需要解释操作顺序的规则旁。运行 `cargo test --workspace --locked --quiet`，包含全部格位规则回算和六种窑批次按图鉴投料验证。 [DX12 图鉴核对](artifacts/runs/t0-lookup-audit-71935ee/verified.json) · [配方撰写约定](../mc_native_plan_v0.2/architecture/08_common_systems.md#s04-配方撰写与图鉴)

已验证徒手取材至播种的逻辑串联、石器预设和工单的 SQLite 重开、取物口堵塞后的恢复、取消返还和工具磨损。杯碗雕刻与土坯成型验证了刀具磨损和空杯返还，晾坯验证了存档继续和采收保留进度。独立场景用正常放置、窑口交互、锄地播种覆盖了两项成果的两种顺序，并在正式烧制中途重开。自然新世界也分别走通播种先行和陶器先行，结果见下方回放。[T0 素材清单](../MC_Pixel_Studio/assets/engine/t0/NOTICE.md) · [湿坯和干坯 DX12 实拍](artifacts/runs/t0-opening-2026-12-10/ceramics-daylight.png)

营地回归覆盖熄火时保存和重新升火、烤架单杯烧水、陶锅两杯煮沸、豆粥用碗领取与食后返还、陶罐余额随存档和搬取保留。取水按中心水格周围的同层八邻判断，三格邻水及以上原量取水，稀疏水面扣一杯。 [营地实拍](artifacts/runs/t0-opening-2026-12-10/camp-water-surface.png) · [取水设计](../mc_native_plan_v0.2/gameplay/M01_classic_world.md#生活取水与有限水量)

捕鱼回放沿用种子 1122 的首窑世界，实际捕获天然鱼并取到整鱼，从自然生成的羊获得带骨羊肉。回归验证分切板带料重开、两份产物都能入包才扣料磨刀、鱼汤加热中途重开，以及返杯返碗。首鱼和首份热食会记入任务书。该回放预置了一部分工位和食材，并按正常交互制作鱼叉及分切板。 [捕鱼回放](artifacts/runs/t0-fishing-2026-12-10/README.md) · [分切板实拍](artifacts/runs/t0-fishing-2026-12-10/fish-on-board-dx12.png)

圈栏回放在种子 1122 的首窑世界用工作台做出栅栏和圈门，两头天然牛跟随持麦玩家走过圈门。关门重开后两头牛仍各自留在圈内，可以在圈内取奶。重新开门后两头牛都能跟随走出。回放供应了木板、木棍和小麦。 [圈栏回放](artifacts/runs/t0-pen-2026-12-10/README.md) · [关门实拍](artifacts/runs/t0-pen-2026-12-10/gate-closed-occupied.png)

2026-12-10 的石材回放使用撤臼前版本和预置原料，验证了格位下单碎石、刻石、放路标、石臼研磨中途重开、烤麦饼和返杯。历史石臼采用 TerraFirmaCraft 的模型，素材来源与许可见素材清单。 [历史回放](artifacts/runs/t0-stonework-2026-12-10/route.txt) · [当时的合成图鉴](artifacts/runs/t0-stonework-2026-12-10/guide.png)

版本 14 的种子 1122 从首次播种和首罐完成后的自然世界继续。实际下潜取两份黏土，用原窑烧成陶锅，在河里捕到一条鱼，从距岸边营地约 150 步的温带草地采回卷心菜。鱼汤加热中重开，倒水返木杯，进食返木碗。同一开局的圈养验收实际采种并收获小麦，以小麦和小麦种子分别引羊、鸡入圈。筑圈使用预置木板和木棍，栅栏与门由工作台制得。重开保留原动物，圈内拾到一枚新产鸡蛋并烤熟。 [自然支线回放与存档](artifacts/runs/t0-side-routes-2026-12-10/README.md)

炭坑工序验证了一段、两段和四段原木的产出。SQLite 回归用同一场景中的三份木炭供窑，验证了烧高温砖、破损停工、冷窑补墙、修补中重开和原批续烧。普通砖与高温砖分开登记，高温砖交付不会推进首件陶器的结业项。 [炭坑和砖样实拍](artifacts/runs/t0-opening-2026-12-10/charcoal-brick-overview.png)

短睡回归覆盖困倦阈值、提前醒来时只按实际已睡时间恢复、短睡中重开，以及晾坯与火堆燃料继续推进。环境回归覆盖涉水和全身浸没的区别、夜间湿漉恰好一小时与超时的区别、靠火晾干、遮挡削弱取暖及温度对窑体冷却的影响。 [草床实拍](artifacts/runs/t0-opening-2026-12-10/straw-bed-camp.png) · [状态候选参数](../mc_native_plan_v0.2/gameplay/M01_classic_world.md#困倦和睡眠)

DX12 客户端从睡眠存档重开，显示起床时刻和进度，到计划 Tick 2010 时结束短睡，下一次保存读到 Tick 2013 且已醒。观测时长包含客户端启动、画面采集和周期保存。 [睡眠界面实拍](artifacts/runs/t0-opening-2026-12-10/straw-bed-live.png) · [计时记录](artifacts/runs/t0-opening-2026-12-10/straw-bed-live.json)

早期农作台原型曾沿用工作台的单批、批量、取消和阻塞待取流程。该批次回归从野生大豆取种，经历两代栽种、有意选种、收获、农作台留种及 SQLite 重开，另做两份果蔬拼盘，吃一份退一个碗。起始木料、锅碗与备餐食材由场景提供。候选单批时间为农作台 6 秒、大豆留种 2 秒、果蔬备餐 3 秒。地质版 13 的生境野株已在石器预设重采，32 个新世界中 28 个有干地路线至主粮种源，30 个可到达即食野株，22 个可到达取水岸段。样方覆盖出生点四周 160 格，使用地表网格路径估计。 [可达性记录](artifacts/runs/t0-farm-2026-12-10/crop-reach.csv) · [农作台实拍](artifacts/runs/t0-farm-2026-12-10/farm-table-daylight.png) · [备餐预览](artifacts/runs/t0-farm-2026-12-10/farm-table-pack.png)

出生点调整后复跑相同 32 个种子。即食野株和取水岸段的干地路线覆盖 32/32，主粮种源覆盖 31/32。五个困难样本按真实世界移动、取水、潜水采黏土、上岸，分别保存重开。在种子 1122 的自然开局用实际材料造工作台和石锄，于 Tick 2026 播下洋葱。重开继续到河岸，于 Tick 2765 带一份黏土上岸，再次重开确认作物里程碑和库存。首窑继续沿用这个世界。 [走查记录与回放](artifacts/runs/t0-spawn-2026-12-10/README.md) · [播种实拍](artifacts/runs/t0-spawn-2026-12-10/first-onion-1122.png)

种子 1122 用自然原料完成木杯、可塑土坯和首件陶罐。两条路线都在正式烧制中途保存并重开，冷却到 40 °C 时登记陶器，随后可取。取罐后可以用木杯倒入和取回水，搬起陶罐时保留余量。记录中的农耕交接页现由 L 打开任务书查看。播种先行的世界已用原田收获洋葱、保存种源并复播。 [SQLite 里程碑核对](artifacts/runs/t0-spawn-2026-12-10/milestones.json) · [首罐使用](artifacts/runs/t0-spawn-2026-12-10/jar-use.txt) · [农耕交接页](artifacts/runs/t0-spawn-2026-12-10/t1-farming-dx12.png)

版本 14 的自然回放补齐沙漠种子 16、雪原种子 20 的结业。两者从徒手取材走到原田播种、潜水采泥、烧陶中途重开、取罐和原田收获复播。种子 16 接着在自造的农作台保留两代大豆的选种结果，并往返草甸采食草莓。种子 1122 另从自然开局做出草床，短睡中重开，醒来取到作为首件陶器的陶锅。冷暖工位用同样材料对照了制炭、取暖、柴烧和炭烧。两种首器及其结业顺序纳入 SQLite 回归。 [回放与候选参数](artifacts/runs/t0-audit-2026-12-10/README.md)

```powershell
cargo test --workspace --locked --quiet -- --test-threads=1
cargo run --locked -p engine-client -- --stone-age --seed 1122 --world worlds/t0-opening.sqlite3
```

### 主世界农业与生态的统一验收

在世界菜单选择 **Create geology world**，或用 `--geology --world <新存档>` 创建。生成版本 12 加入沙漠、低地雪原、寒地林、高山草甸及冷暖山峰，保留温带已有的六种树和六种花草。生成器版本 16 补入可播小麦、棉和甘蔗。林业版本 17 保留地形，加入分类树干、杨冠杂色和果位。版本 18 新增陆地沙面的小片含盐沙。相邻区域的类别差异决定哪里成河，局部地势与侵蚀决定宽滩、窄谷和岸坡。出生点核对取水、上岸和采泥路线，优先选择自然兽群可出现的营地。四季各八个游戏日，影响草木颜色、雨雪、地表薄雪、苹果采摘和作物周期。存档继续使用创建时的生成版本。

首批共 24 项食材与饮水。14 种可栽培作物使用携带作物和品系的通用种子，水稻需要紧邻有水的地块。普通收获时保留原品系，用锄头在成熟植株上人工选种，至少经历三代后才有机会获得丰产品系。树苗自然生长至少两个游戏日。牛、羊、猪、鸡和淡水鱼随适生地区生成，支持对应的采集、捕获和陆生动物喂食繁殖。HUD 显示蛋白质、脂肪、维生素、微量元素、饱食度与水分。

统一验收的主回放使用种子 `1122` 的 SQLite 世界，切换九处地貌与同机位四季，核对薄雪形成和消融、五类动物生成、取奶、剪毛、下蛋、捕获鱼、天然大豆取种和栽种收获，以及从河里装水、煮粥、进食和饮水。另建同种子的采种世界核对六种生境。回放用相机定位及世界时间检查点，采集和进食等使用正常玩法动作，各阶段保存并重开世界。 [地形与植被规划](../mc_native_plan_v0.2/gameplay/M01_classic_world.md#开工与阶段验收) · [农业与食物规划](../mc_native_plan_v0.2/gameplay/M05_agriculture.md)

```powershell
cargo test --workspace --locked --quiet
cargo run --locked --release -p engine-store --example world_ecology_replay -- artifacts/runs/ecology-review
cargo build --locked --release -p engine-client
.\target\release\engine-client.exe --world artifacts/runs/ecology-review/season_winter.sqlite3 --capture-frame artifacts/runs/ecology-review/season_winter.png --view-radius 2 --render-radius 2
```

回放使用新输出目录，生成 `verified.json` 和各检查点的截图存档。`peak_panorama.sqlite3` 和 `snow_peak_panorama.sqlite3` 可用视距 3 查看山脊。

#### 农业集成验收

以 `df9b0f4` 为基线，合入截至 `f0a8050` 的五个农业提交。复核时为湿度与退化的 16 种耕地状态统一接入原版耕地音效，包括从旧音源清单加载时的音效查找。全工作区 237 项发行构建测试通过。 [测试日志](artifacts/runs/agriculture-integration/workspace-tests.log) · [音源核对](artifacts/runs/agriculture-integration/audio-check.json)

种子 1122 通过九处地貌、四季、五类动物、14 种种源及大豆种植至进食饮水的回放。鱼在捕捞后第 1 日无补充，第 3 日补 1 条，保存重开后个体数稳定。32 个种子的分布结果逐行等于农业分支的结果。两份版本 12 的实际旧存档副本均通过读取、另存、重开及继续模拟，生成版本仍为 12。 [统一回放](artifacts/runs/agriculture-integration/world/verified.json) · [种源分布](artifacts/runs/agriculture-integration/crop-reach.csv) · [旧档复核日志](artifacts/runs/agriculture-integration/legacy-roundtrip.log)

DX12 使用本地 26.3 材质和农业覆盖包复拍五类动物、冬季、六种耕地状态、稻田水槽和版本 12 的农田。 [截图日志](artifacts/runs/agriculture-integration/dx12-captures.log) · [耕地状态](artifacts/runs/agriculture-integration/gallery/farmland.png) · [稻田水槽](artifacts/runs/agriculture-integration/gallery/irrigation.png)

```powershell
cargo test --workspace --release --locked
python -X utf8 tools/vanilla-reference/prepare-world-audio.py
cargo run --release --locked -p engine-store --example world_ecology_replay -- artifacts/runs/agriculture-integration-new/world
cargo run --release --locked -p engine-store --example agriculture_gallery -- artifacts/runs/agriculture-integration-new/gallery/gallery.sqlite3 artifacts/runs/agriculture-integration-new/gallery
```

#### 流体与农业合并候选

候选从有限水 `5670184` 合入农业验收版 `bb5106b`，两者都基于 `main` 的 `df9b0f4`。农业验收版中，湿润和退化的 16 种耕地状态统一映射到原版耕地音效。普通耕地和水稻沿用统一水格查询，待确认的薄水低于灌溉阈值。 [音效清单复核](artifacts/runs/fluid-agriculture-integration/audio-check.json)

全工作区 256 项 Release 测试通过。种子 1122 的农业生态回放与农业验收版逐字段一致。新建普通世界和有限水世界分别确认 SQLite 版本 2 和 3。DX12 复拍了耕地、稻田水槽、牛和薄水排空。 [测试日志](artifacts/runs/fluid-agriculture-integration/post-gravity/workspace-tests.log) · [回放对照](artifacts/runs/fluid-agriculture-integration/post-gravity/replay-comparison.json) · [耕地实拍](artifacts/runs/fluid-agriculture-integration/gallery/farmland.png) · [稻田水槽实拍](artifacts/runs/fluid-agriculture-integration/gallery/irrigation.png)

有限水跳过竖井中的薄层裁剪。14 格竖井中的 56 份水全部进入出口，封闭水柱落到底后保持原水量。池子仍在 139 Tick 排空，回收从 1,823 份增至 1,836 份，封闭池保存 2,050 份。16 格的薄水回放仍在开口后 48 Tick 排空，128 份中回收 59 份，裁剪 69 份。保存重开后结果一致。 [旧规则复现](artifacts/runs/fluid-agriculture-integration/post-gravity/gravity-before.log) · [重力回归](artifacts/runs/fluid-agriculture-integration/post-gravity/gravity-after.log) · [流体回放](artifacts/runs/fluid-agriculture-integration/post-gravity/finite-water/verified.json) · [有限双流体联测](#有限双流体联测)

```powershell
cargo test --workspace --release --locked
python -X utf8 tools/vanilla-reference/prepare-world-audio.py
cargo run --release --locked -p engine-store --example world_ecology_replay -- artifacts/runs/joint-recheck/ecology
cargo run --release --locked -p engine-store --example finite_water_lab -- artifacts/runs/joint-recheck/finite-water
```

#### 版本 12 与原版的对照

主线合并验收使用新建世界。种子 `1122` 覆盖九处地貌、四季、五类动物和农业闭环，冬季薄雪从 271 格消融到 34 格。本次实机复拍了冬季、牛和稻田水槽。分布和行为的对照以 1.12.2 源码与 26.3 数据为依据。

| 项目 | 当前实现 | 原版差异 |
|---|---|---|
| 群系 | 九种地表群系，根据地形、海拔、温度、湿度与河道位置选择。四季影响植被颜色、降水和地表薄雪。 | 1.12.2 使用 `GenLayer`，26.3 使用多噪声气候采样及群系生成配置。群系边界、植被组合和季节属于项目的独立设计。 |
| 动物生成 | 以 16×16 的空间格在玩家附近做一次调查。常见地貌从牛、羊、猪、鸡中选一种，尝试成对出现；寒地林、雪地和高山草甸的陆生动物候选为羊。湿处生成通用淡水鱼。 | 两个原版参考的常见温带群系按权重生成四只一群。26.3 针叶林仍有牛猪鸡等，雪原以兔和北极熊为出发点，河流有鲑鱼和鱿鱼的独立水生生成规则。 |
| 喂食与繁殖 | 牛羊吃小麦，猪吃马铃薯，鸡吃通用种子。两只成体喂食后产幼体。 | 牛羊的食物一致。原版猪还吃胡萝卜和甜菜根，鸡的食物由具体种子类型决定，幼体可以喂食加速成长。 |
| 奶、毛、蛋和鱼 | 用杯取奶，剪羊得到一份羊毛，取奶、再剪毛与母鸡下蛋都采用 3000 tick 的间隔。淡水鱼可击打取得食材。 | 原版用桶取奶，成年牛可连续取奶；剪毛得到 1–3 份羊毛，羊吃草后再生羊毛；鸡通常随机间隔 6000–12000 tick 下蛋。26.3 还可以用水桶收取活鱼。 |
| 模型、材质与声音 | 动物使用程序化盒体和颜色图块，按格游走。 | 分物种的贴图与关节动作、幼体模型、环境声、受伤声和采集反馈仍有差距。26.3 的牛、猪、鸡还有气候外观变种。 |

[1.12.2 服务端源码](../references/minecraft-1.12.2/sources/server/net/minecraft) · [26.3 本地原版档案](../references/minecraft-26.3/client.jar) · [26.3 发行说明](https://www.minecraft.net/en-us/article/minecraft-java-edition-26-3)

#### 动物模型、运动与声音复核

牛、羊、猪、鸡和淡水鱼的头、躯干、四肢按物种比例绘制。默认使用构建时从共享资产目录嵌入的 26.3 原版贴图。贴图缺项时使用同目录提供的内置原创贴图，两条路径均覆盖陆生幼体与剪毛外观。五套原创面片的矩阵与 PNG 在 [MC Pixel Studio 共用资产目录](../MC_Pixel_Studio/assets/source/wildlife/README.md) 维护。野生动物群以各自的群落中心划定活动范围。动物随机选择可走的目的地，平地按目标方向直走，遇到障碍会绕行。到达后才重新决定去向或停留。陆地动物避开水格，鱼仅在水中选点。移动段在同一落点接续，摆腿从起步到停步渐变。相向或交叉的动物会侧让，窄处可以短暂交叠通过。上下台阶时按脚下表面高度和碰撞边界抬脚、落脚。身体撞上地形时停在可站立的位置，并暂时绕开刚失败的那一步。用 `cargo test --locked --release -p engine-core --lib wildlife::tests` 可复查会车、一格台阶、半格台阶和关门中断。羊在草地停留时会下移头部并轻轻点头，咬草时播放草材质音效。牛按原版保留正常的站姿和活动。

用 `cargo run --locked --release -p engine-store --example wildlife_terraces -- artifacts/runs/wildlife-terraces` 可生成台阶交汇测试场并运行 24,000 Tick 回放。内场 9×9，含五个高度、半格和一格台阶、交叉口与窄道。两只羊从各自位置按普通游走规则活动。输出包含起始存档、一次高低差会车前的存档、逐 Tick 轨迹和相遇报告。被挤到拐角后若第一步受到地形阻挡，动物会沿可走的路线回到当前格内，再尝试下一段。

固定机位 DX12 场景放置三个群落共 15 只动物，前后分别预热 15 秒、采样 8 秒。Tick P95 为 0.096 → 0.087 ms，P99 为 0.136 → 0.203 ms，两轮都没有积压。原版的游走也先选随机目的地，再由寻路执行。 [改前断步回归](artifacts/runs/t0-animal-motion-review/baseline-motion-tests.txt) · [帧与 Tick 样本](artifacts/runs/t0-animal-motion-review/profile-comparison.json) · [羊吃草实拍](artifacts/runs/t0-sheep-grazing-review/sheep.png) · [1.12.2 羊头动画](../references/minecraft-1.12.2/sources/client/net/minecraft/client/model/ModelSheep2.java) · [1.12.2 随机游走](../references/minecraft-1.12.2/sources/server/net/minecraft/entity/ai/EntityAIWander.java)

音效从本地音源配置读取，用现有世界事件播放。回放核对取奶、剪毛、捕获鱼和下蛋对应的原版声音事件，同时生成五类动物的机位存档和剪毛后的对照存档。

```powershell
python -X utf8 tools/vanilla-reference/prepare-world-audio.py
cargo run --release --locked -p engine-store --example world_ecology_replay -- artifacts/runs/wildlife-review
cargo build --release --locked -p engine-client
.\target\release\engine-client.exe --world artifacts/runs/wildlife-review/cow.sqlite3 --capture-frame artifacts/runs/wildlife-review/cow.png --view-radius 2 --render-radius 2
```

新世界的玩家背包初始化放入一件「应急口粮」作为占位。带 26.3 资源时图标使用本地曲奇贴图，食用效果随食品方案确定。

#### 跨群系种源

生成版本 13 在每个 12×12 地表网格尝试放一片同种野生作物。主粮每斑目标 3–6 株，普通野菜 2–4 株，特产 1–3 株，实放株数由地形和生境决定。以温带草地的小麦、菜豆、草莓，林里的洋葱、白蘑菇，暖干灌丛的番茄、花生，寒地林的马铃薯，以及高山草甸的胡萝卜、卷心菜作为主要种源。河岸低滩贴水生水稻，较高草岸有黄瓜、大豆，暖河岸还有西瓜。灌丛草地可找到次生小麦，温带林也有次生马铃薯。旧世界的新开区块继续按原版本生成。

在与版本 12 相同的 32 个种子上，对出生点周边 321×321 地表抽样。野株占比为 0.76%–3.04%，最密的 16×16 移动窗口从 67 株降到 23 株。干地网格能抵达主粮的样本由 27 个增至 28 个，路径为 2–175 步。4 个样本在该范围内的干地搜索未连到主粮，其中 2 个雪原样本沿干地找得到可直接吃的野株。地表格数是路线估计。 [32 种子 CSV](artifacts/runs/cross-biome-seeds-review/crop-reach.csv) · [抽样程序](artifacts/runs/cross-biome-seeds-review/crop-reach.rs)

种子 1122 的新世界回放在六种主要生境采集并拾取全部 14 种种子，最后保存重开核对种子与应急口粮。回放使用相机定位到采点附近，再走正常采集动作。 [采种坐标和统一回放](artifacts/runs/cross-biome-seeds-verified/verified.json) · [采种世界](artifacts/runs/cross-biome-seeds-verified/seed-collection.sqlite3)

```powershell
cargo test --locked -p engine-core climate_v12_keeps_old_wild_plants
cargo run --release --locked -p engine-store --example world_ecology_replay -- artifacts/runs/cross-biome-seeds-new
```

#### 野群生成与自然补群

首次探索按 16×16 地表分段调查一次。对照 1.12.2 的世界生成代码和 26.3 的群系生成表，陆生动物先按群系抽取物种，再为同种动物寻找草地与可站空间。温带草地、林地、寒地林按羊、猪、鸡、牛权重 12∶10∶10∶8 抽取，每段 10% 尝试生成一群，目标 4 只。灌丛和干燥河岸沿用该物种池，尝试率分别为 5% 和 8%。高山草甸尝试 2–4 只羊，低地雪原、沙漠和裸岩峰没有这四类陆生动物的生成项。淡水鱼按 26.3 鲑鱼的 1–5 只规模单独抽取，每个分段有 50% 的鱼群尝试率，候选点要位于天然水域，且当前有至少两格水深和相邻水格。 [1.12.2 生成代码](../references/minecraft-1.12.2/sources/server/net/minecraft/world/WorldEntitySpawner.java) · [26.3 群系数据档案](../references/minecraft-26.3/client.jar) · [26.3 发行说明](https://www.minecraft.net/en-us/article/minecraft-java-edition-26-3)

自然补群使用项目试验值。每次猎捕或捕捞记录原群的缺额，仍有存员时从最后一次猎捕等 2 个游戏日，猎空则等 3 个游戏日。之后原生境仍适合且生成点距玩家水平 24–64 格时，每群每游戏日至多补 1 只。缺额和到期时间随存档保存。旧存档保留既有个体与已调查分段，登记过原群位置的新个体才参与补群。

同一批 32 个种子出生活动 41 Tick 后，7 个温带草地样本有 4–12 只，3 个林地样本有 12–16 只，8 个寒地林样本有 0–28 只，4 个沙漠样本均为 0。计数包含附近交界地貌和水域。回放用真实捕捞操作、SQLite 重开及第 1 日与第 3 日检查点验证补鱼。单元测试覆盖依然成群与猎空的不同冷却、玩家距离、逾期只回补 1 只及水位下降。 [改动前样本](artifacts/runs/wildlife-population-baseline/first-world.csv) · [改动后样本](artifacts/runs/wildlife-population-sample/first-world.csv) · [验收记录](artifacts/runs/wildlife-population-verified/verified.json)

```powershell
cargo test --locked -p engine-core wildlife
cargo run --release --locked -p engine-store --example world_ecology_replay -- artifacts/runs/wildlife-replay-new
```

#### 耕地湿度与退化

普通耕地的湿度为 0–7。同层两轴各 4 格内的水和直落地面的雨可补到 7，附近水格改变时立即复查，平时每游戏小时检查。没有补水时每游戏小时干一级，水格未加载时暂停结算。干、微湿、湿的生长系数分别为 60%、80%、100%。水稻继续要求同层共边水格。被动湿润只检查世界中的实际水块。

作物按世界 Tick 累加确定的生长进度。小麦每四个世界 Tick 累加三次进度，非冬季全程湿润时约 32 秒成熟，无水时约 53 秒。其余可栽培作物的基础成熟时间为四分之一个游戏日。冬季按一半速度精确累加，湿度变化与水稻断水按当时的条件结算。读档继续累计已保存的整数与小数进度。后续育种由选出的可遗传性状改变该品系的固定成熟时长。

湿度归零持续半个游戏日后，耕地转成退化耕地，原来的田格和作物保留。退化田成熟收获返还 1 份种子，丰产品系本次少产 1 份。补水能恢复湿度。退化田空置、持续补水一个游戏日后恢复土质。耕地外观保持低 1/16 格，探针显示 0–7 湿度和退化状态。基础耕地方块可以从旧存档加载，首次检查时按周边条件更新。

同季测试核对第 4 格斜角、第 5 格、上下层水、未加载邻域、玻璃遮雨、断水和养地。统一回放继续核对种植收获和 SQLite 重开。对照图前排为正常耕地、后排为退化耕地，每排从左到右为干、微湿、湿。 [统一回放结果](artifacts/runs/farmland-ecology-review/verified.json) · [耕地对照](artifacts/runs/farmland-gallery-verified/farmland.png)

```powershell
cargo test --locked -p engine-core farmland
cargo run --release --locked -p engine-store --example world_ecology_replay -- artifacts/runs/farmland-ecology-new
cargo run --release --locked -p engine-store --example agriculture_gallery -- artifacts/runs/farmland-gallery-new/gallery.sqlite3 artifacts/runs/farmland-gallery-new
./target/release/engine-client.exe --world artifacts/runs/farmland-gallery-new/farmland.sqlite3 --capture-frame artifacts/runs/farmland-gallery-new/farmland.png --resource-pack 26.3 ../references/minecraft-26.3/client.jar --view-radius 2 --render-radius 2
```

### 农业材质展示场

展示场是独立 SQLite 世界。出生后沿木板路向前，依次经过六种花、六种树苗和地被，再到三组作物。每组从近到远摆种子台、野生植株、幼苗和成熟株。按 `E` 可查看背包内 14 种种子样品。种子图标根据作物品系选择，种子本身仍沿用通用物品定义。

花卉和大部分树苗从本地 26.3 参考档案读取。鸢尾、龙胆和白蘑菇暂用原版蓝色兰花、绒球葱和棕色蘑菇作外观参照。贴图覆盖包使用 Farmer’s Delight 和 Croptopia 固定提交的 55 张作物、食材、种子与苹果苗 PNG，附两份 MIT 许可。生成包后，当前工作目录自动选用参考档案的地质世界也会加载覆盖包。 [Farmer’s Delight 许可](https://github.com/vectorwing/FarmersDelight/blob/dd8b9b0bfec916a2da88a6d64e3a37f4a02c3259/LICENSE) · [Croptopia 旧版许可](https://github.com/ExcessiveAmountsOfZombies/Croptopia/blob/bae8e837dbb1743fd6b73a93cc320f0c0800fc14/LICENSE)

```powershell
python -X utf8 tools/visual-reference/agriculture_art.py
cargo run --locked --release -p engine-store --example agriculture_gallery -- worlds/agriculture-showcase.sqlite3 artifacts/runs/agriculture-showcase
cargo build --locked --release -p engine-client
.\target\release\engine-client.exe --world worlds/agriculture-showcase.sqlite3 --resource-pack 26.3 target/agriculture-art.zip --resource-base ../references/minecraft-26.3/client.jar
```

重建时选用新存档名和新截图目录。展示程序会为各机位生成 SQLite 副本与 `positions.json`，可对副本使用 `--capture-frame`。

展场的地表下统一铺土，稻田水槽可以透过水面看见土底和耕地侧壁。耕地比普通土地低 1/16 格，临水侧壁绘制到实际耕地高度，超过该高度的水面侧边单独绘制。西瓜沿地表铺藤，成熟后在藤边结出低矮的果实。展示程序另存 `irrigation.sqlite3` 和 `watermelon.sqlite3` 两个近景机位。

后续开发按 [双版本长期目标计划](../mc_native_plan_v0.2/delivery/implementation_plan_v0.2.1.md#双版本长期目标计划) 推进，代码工作可参考项目级 [Ponytail](../.agents/skills/ponytail/SKILL.md)。

最新阶段的[原版物品清单、筛选与背包计划](../mc_native_plan_v0.2/delivery/implementation_plan_v0.2.1.md#原版物品筛选与机制对齐)和[流体并发更新试验](../mc_native_plan_v0.2/architecture/06_simulation.md#流体的并发更新试验)在各自的权威文档维护。

| 目录 | 用途 |
|---|---|
| [engine/core](engine/core/src/lib.rs) | 自研体素状态、坐标、密集分段、世界写入与无界面逻辑步 |
| [engine/client](engine/client/src/main.rs) | 原型窗口、操作、HUD、后台网格和图形呈现 |
| [engine/store](engine/store/src/lib.rs) | SQLite 世界存档、检查点和中断恢复测试 |
| [tools/p0](tools/p0/src/main.rs) | 回放、存储 A/B 对照、CPU 网格验证和微基准 |
| [fixtures/p0](fixtures/p0/two_sections.json) | 自制的两个相邻区块及每步预期结果 |
| [third_party/rc-world](third_party/rc-world/README.md) | 供 P0 对照工具使用的固定 Rustcraft 快照和许可 |
| [artifacts/p0](artifacts/p0/2026-12-08-wp02.csv) | P0 Release 基准原始数据 |
| `target/` | Cargo 生成的构建和测试产物 |

## 原版物品目录的复现

在当前 worktree 的 `target/vanilla-catalog` 用 Java 25 运行本地 26.3 服务端的离线数据生成器，入口参数为 `-DbundlerMainClass=net.minecraft.data.Main -jar <26.3 server.jar> --reports --output 26.3`。随后运行 `python -X utf8 tools/vanilla-catalog/export.py`，默认导出到 `target/vanilla-catalog/export`。导出器读取本地报告、客户端物品定义、语言文件和 1.12.2 的注册源码。首次缺少中文缓存时，通过本地版本描述指向的官方资源索引获取并核验语言文件。 [两版目录与筛选规则](../mc_native_plan_v0.2/delivery/implementation_plan_v0.2.1.md#物品目录和候选顺序)

### 首批 60 项的实验场入口

60 个批准的 ID 均可在客户端目录中查询，包含 59 个可持有条目和空气世界状态。41 个方块物品经摆放和 SQLite 重开回归。目录与实验场使用 26.3 的物品 ID，存档依旧保存原生注册名。快捷栏显示物品图标，选中时显示物品名。新方块材质从配置的 26.3 资源档案读取，采集来源、配方和加工路径随玩法方案决定。 [60 项清单](../mc_native_plan_v0.2/delivery/vanilla_items_26.3_direct.csv)

在开发目录的一个 PowerShell 窗口启动实验场，再在另一个窗口查询或领取目录物品。最后一个命令会把水桶放进实验场背包。给定数量时允许 1–64，空间不足的领取请求整体撤回。

```powershell
cargo run --release --locked -p engine-client -- --runtime-lab --world worlds/direct-catalog.sqlite3 --resource-pack 26.3 ../references/minecraft-26.3/client.jar
& .\target\release\engine-client.exe control catalog
& .\target\release\engine-client.exe control give minecraft:water_bucket
```

### 背包右侧物品目录

按 `E` 打开随身背包，目录在背包右侧从屏幕上沿排到底部。背包沿用居中坐标。顶部可筛选主类和子类，底部固定搜索框。默认目录将图标直接排在深色底板上，组间用短虚线和少量留白分隔。浏览和搜索沿用同一套物品家族顺序，例如不同原木与通用木材相邻，铁矿石、铁锭和铁块相邻。 [M12 侧栏方案](../mc_native_plan_v0.2/gameplay/M12_inventory_catalog_sidebar.md)

搜索接受中英文名称、别名、ID、用途标签及拼音。可用 `shigao`、`shi gao`、`sg` 或 `shi镐` 找石镐，`铁ingot` 可找铁锭。拼音匹配参考了 JustEnoughCharacters 的全拼、首字母及混合输入方式。 [参考模组](https://github.com/Towdium/JustEnoughCharacters) · [DX12 主线验收](artifacts/runs/catalog-pinyin-3eb81ed/verified.json)

左侧页签显示「获取方式」和「用途」。指向物品时可用 R、U 直接查阅。图标、名称和数量在同一行，说明文字使用较小的浅青灰字。窄栏将较长的卡片标题排成两行。使用 DX12 复核默认目录、窄窗、分类筛选、拼音搜索和配方切换。 [实拍与记录](artifacts/runs/catalog-compact-readability/final/verified.json)

通过 `--runtime-lab` 或 `--debug` 启用本机调控后，可在物品详情里领取默认物品或自定义数量与剩余耐久。可编辑项随物品定义显示。无效参数或空间不足时，领取请求整体撤回。

以 26.3 材质预览侧栏时，显式传入本地客户端档案。目录图标和背包使用同一套已加载材质。

```powershell
cargo run --locked -p engine-client -- --runtime-lab --world target/catalog-review.sqlite3 --resource-pack 26.3 ../references/minecraft-26.3/client.jar --render-radius 1
```

侧栏文字与背包采用同一套字号缩放，中文按实际屏幕像素字号栅格化，字形只绘制一层。嵌入字体由 Google Fonts 的 Noto Sans SC 常规字重生成子集，覆盖 GB2312 及常用全角标点，程序分发附带 OFL 许可。 [字体来源](https://github.com/google/fonts/tree/1179807583d55291a13604e30b6affd988d08bb4/ofl/notosanssc) · [许可](../MC_Pixel_Studio/assets/engine/NOTO-SANS-SC-OFL.txt)

## Windows 便携试玩包

[NativeSandbox-P2-win-x64.zip](dist/NativeSandbox-P2-win-x64.zip) 是 P2 的 Windows x64 Release 包。完整解压后双击 `Start.cmd`。种子 1122 的默认试玩存档写在解压目录的 `worlds/survival-p2.sqlite3`。客户端内置场景和着色器，运行环境需有可用的 DX12 或 Vulkan 显卡驱动。

包内附中文试玩说明和第三方许可。已从含中文和空格的新解压路径启动，同一包内存档先用 DX12 保存、再用 Vulkan 重开并继续保存。需要重新出包时，在开发目录执行 `pwsh -File .\tools\package-p2.ps1`，输出到 `dist/`。[打包脚本](tools/package-p2.ps1)

## 从 PowerShell 运行

```powershell
Set-Location -LiteralPath 'F:\Minecraft New\development'
cargo run --locked -p engine-client
cargo fmt -p engine-core -p engine-store -p engine-client -p p0-lab --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo run --locked -p p0-lab -- replay
cargo run --release --locked -p p0-lab -- benchmark
```

`replay` 默认读取内置测试场景，也接受一个 JSON 文件路径。格式化检查覆盖自研包。固定的第三方源码使用上游原有格式。

## 统一入口与本机调控

在开发目录运行 `cargo run --locked -p engine-client` 打开世界菜单。可选择现有存档、以调试模式进入、创建流式生存世界、打开实验场或进入庭院。游戏内释放鼠标后可点 **Worlds** 保存并回到同一个窗口的菜单。直接指定 `--world <文件>` 仍可用于自动化测试，`--streaming` 选择流式生存世界，`--debug` 打开指定生存世界的本机调控。

调试面板可点击切换炉策略、装卸试验机器、暂停、单步及重载材质。应用只处理其窗口收到的单键操作，Ctrl、Alt 和 Windows 键组合保留给系统。普通生存中，Tab 打开物品栏和图鉴目录，F4 查选中物品的用途。世界菜单也支持鼠标选择。

```powershell
& .\target\debug\engine-client.exe control list
& .\target\debug\engine-client.exe control status
& .\target\debug\engine-client.exe control pause
& .\target\debug\engine-client.exe control step
& .\target\debug\engine-client.exe control resume
& .\target\debug\engine-client.exe control material-reload fixtures/materials/palette.json
& .\target\debug\engine-client.exe control terrain-trees sparse
& .\target\debug\engine-client.exe control furnace 5 1 5
& .\target\debug\engine-client.exe control toggle-furnace 5 1 5
& .\target\debug\engine-client.exe control module-load fixtures/runtime-lab/smelter.json
& .\target\debug\engine-client.exe control deploy-smelter 6 1 6
& .\target\debug\engine-client.exe control module-unload
```

多个调试会话并行时，在子命令前指定 `--session <ID>`。变更请求在目标会话的模拟步执行，返回应用 Tick、有效模块修订和对象状态。暂停时可读取对象，变更会提示先继续运行。界面和本机命令使用同一宿主逻辑。 [命令实现](engine/client/src/control.rs)

## 流式世界与原生材质

新流式世界从玩家附近分段开始，按固定种子在移动时加载邻域，驱逐可复原的未编辑分段，保留有编辑或活动实体的区域。世界坐标读取区分已加载、未驻留和越界。SQLite schema 1 以可选元数据记录流式状态，事务内只写变化的分段。旧实验场和 P2 场景继续用各自现存的世界范围。

有生成历史的流式调试世界支持 `control terrain-trees normal|sparse`。应用后首次生成的新区域使用新密度，已生成区域记录原密度，卸载再生成时也按原有规则。DX12 实测在同一会话的 Tick 5 从正常修订 1 切到稀疏修订 2，读档保留修订 2。固定场景和缺生成历史的旧流式存档会拒绝调节并保持原规则。

方块使用自有分面纹理。修改 [材质样例](fixtures/materials/palette.json) 后用调试面板重载，新纹理通过校验才提交，旧网格结果按版本失效。实验场有磨砂玻璃和投石样品。选中第 4 格石头并按 X，可检查投射物扫掠、首次命中和落地回收。石头命中后进入撞击面外的格子，转为普通掉落物。普通掉落物会在主动模拟中老化并过期。

本轮在 Windows DX12 实际验证同一个窗口从新建生存世界返回菜单、进入实验场、按坐标调炉、冻结和单步、材质变更及失败回退。另一次验收全程向目标窗口发送鼠标事件，暂停停在 Tick 11、单步恰好到 12，点击 Worlds 保存返回，调试会话注销。流式存档在 DX12 创建，经 Vulkan 显示和继续保存。旧 P2 存档的副本也通过读取和保存。

### 新世界启动与地形基准

[冷启动与运行性能联合验收](docs/performance-integration.md)记录了主线对照、深河床预览、跨后端回放与复核命令。

固定种子和半径的 Release 基准记录首次可游玩、完整预生成、地形指纹、后台帧时间与资源峰值。 [性能审计与复现](docs/worldgen-performance.md)

### 天光、方块光与太阳能查询

天光和方块光各用 0–15 级，分别传播。天光按列缓存直达高度，编辑只刷新受影响的列和邻域。默认平滑光照使用顶点采样，启动时可用 `--flat-lighting` 切换为按面采样。两种显示模式共用计算光级。核心的 `Game::solar_irradiance` 根据见天状态、面板朝向和天气提供归一化直射及散射因子，当前按垂直见天判断遮挡。

以 26.3 原版光照引擎为基准核对封顶、开孔、玻璃、火把与撤光源的传播。在 Windows DX12 实测了同机位房间对照、平滑与平面采样切换，以及破坏分段边界方块后室内随即变亮。 [计算与显示设计](../mc_native_plan_v0.2/architecture/07_render_animation.md#光照计算与显示) · [房间实拍](artifacts/runs/lighting-room-2026-12-10/room-lighting.png) · [实机记录](artifacts/runs/lighting-room-2026-12-10/verified.json)

有限场景的外侧按空旷天空取样，未驻留分段保持未知。平滑采样时，缺失的角点样本使用当前面的亮度，避免实验平台外沿出现黑线。 [同机位对照](artifacts/runs/fire-and-platform-light-2026-12-10/platform-light-comparison.png)

## 地质世界原型

`codex/vegetation` 从引擎共同基线 `6d686d7` 开始。地质生成版本 10 的植被批次包括橡树、白桦、云杉、杨树、苹果树、金合欢，以及蒲公英、虞美人、滨菊、矢车菊、鸢尾、龙胆。它们随现有草地、林地、河岸、灌丛和雪地分布，已生成的版本 8、9 存档继续用原生成规则。用 `control catalog` 可以查物品 ID。

版本 10 的地质原型从树叶取得树苗。自版本 17 起从成熟树冠取带芽叶枝，制苗流程见[林业与农作台科研](#林业与农作台科研)。花卉可采下再种。树苗按世界 Tick 累计生长，普通田间基准为两个游戏日（48,000 Tick），地形与供水档位见林业说明。遇到遮挡会等待空间腾出，栽种时间随 SQLite 存档保存。开局从野外成熟树取得木材，家种树木用于长期补给。设计上施肥影响品质和产量，生长加速留给后期技术。T0 的橡木和白桦原木分别保留树干和去皮木段。两种木段可在合成格中用小石工具或石斧加工成同一种「木材」物品，ID 为 `sandbox:lumber`。物品堆通过 `Stack::wood_species()` 读取来源，通过 `Stack::block()` 读取对应的放置状态。不同树种分堆，劈成木棍后可把树种带入工具。工具详情和磨损共用 `Stack::max_durability()`；涉及多根不同木棍时按耐久最低的木材计算。硬度、重量和木柄耐久系数由 `WoodSpecies::properties()` 提供。树形中仍共用橡木树干的树，按橡木木材计算。

207 项工作区测试通过。固定种子样本覆盖六种树冠和六种野生花。栽种与 SQLite 回归覆盖两个游戏日的下限、成长途中重开、解除遮挡和旧版树苗进度转换。

启动器选择 **Create geology world**。从 `development` 目录运行时也可指定种子与独立存档，调试命令从第二个终端运行。

```powershell
cargo run --locked -p engine-client -- --geology --seed 1122 --debug --world worlds/geology-v8-review.sqlite3
.\target\debug\engine-client.exe control locate ore iron
```

版本 8 的基础地质世界水平范围为 8,192 × 8,192 方块。平原河段生成贴近水面的低岸台面，两岸宽度分别变化。宽河的河床沿横断面逐步加深，浅边以沙为主，深一些的河段出现连续的沙砾床和黏土斑块。水草在有水覆盖的沙底或黏土底稀疏成簇，采收后该处保持水体。高原河谷保留深切剖面。以前的流式和地质存档按各自生成版本读取。

种子 1122 的 Z=42 断面水道宽 14 格、最深 4 格，两侧岸顶均为 y=21。附近生成样本内核对了三种沉积物和 54 格水草。同机位比较中，采样范围内 991 个齐水沙砾格上的地被从 224 株减到 0。 [河岸、水草与断面实拍](artifacts/runs/riverbanks-aquatic-2026-12-10/river-review.png) · [生成断面](artifacts/runs/riverbanks-aquatic-2026-12-10/profile.csv) · [岸边地被对照](artifacts/runs/riverbanks-cover-2026-12-10/shore-cover-review.png)

生成版本 7 在相同的 15 个水下数据页里把水草从 56 格减到 14 格。种子 1122 的 Z=42 断面保持 14 格宽、最深 4 格，附近仍有沙、沙砾和黏土。 [同机位河床对照](artifacts/runs/river-swim-2026-12-10/riverbed-comparison.png) · [新生成断面](artifacts/runs/river-swim-2026-12-10/profile.csv)

生成版本 8 依据群系和两个尺度的连续噪声生成密林、散生树和开阔地，树冠保留交叠处的树干与地形。种子 1122 的 53 个可植地为主的 32×32 格样本中，有 10 个样本只有 0–1 棵树、11 个有 4–10 棵、23 个有至少 18 棵。两版的河道、地面高度和群系在采样区一致。 [树木分布对照](artifacts/runs/sky-forest-2026-12-10/forest-comparison.png) · [样本统计](artifacts/runs/sky-forest-2026-12-10/forest-density.csv)

已用版本 8 对三个种子的中心区域重采地表群系与高度。沙漠、低地雪原、高山、季节和各区域的植被方案见 M01。 [群系过渡与季节候选](../mc_native_plan_v0.2/gameplay/M01_classic_world.md#群系过渡与季节候选) · [树种、地被与花卉规划](../mc_native_plan_v0.2/gameplay/M01_classic_world.md#树种地被与花卉规划)

植被开工的第一条对照是种子 1122 的 `z=224` 草地至河道样线。当前工作区 200 项测试通过。新植被、群系过渡、高山、季节及早期食物供给的阶段验收在 M01 维护。 [开工与阶段验收](../mc_native_plan_v0.2/gameplay/M01_classic_world.md#开工与阶段验收)

定位指令从当前位置在 512 方块内查询铁矿床并返回坐标和距离，可以定位尚未加载的地形。安山岩和凝灰岩用于本轮剖面，挖掘时共用石材产物。

地质世界优先读取项目的 `references/minecraft-26.3/client.jar`，地表与铁矿露头用 26.3 资源。也可用 `--resource-pack 26.3 ZIP` 显式指定。DX12 使用种子 `1122` 复核了河谷、河水、沙砾、草地和铁矿露头。同一种子已在运行中的调试会话完成铁矿查询和保存。 [地质生成与矿床](engine/core/src/terrain/geology.rs) · [原版与地形模组参考](../mc_native_plan_v0.2/gameplay/M01_classic_world.md#地形与矿床的联合原型)

同尺度地形对照采样三个种子各 4,096 × 4,096 方块，鸟瞰按 8 方块间隔采样，剖面从实际生成的方块逐格读取。当前输出在 `target/terrain-atlas/floodplains`。已有版本 3 剖面时，可加 `--compare-with target/terrain-atlas` 生成同坐标对比 `river-sections.png`。

```powershell
cargo run --locked --release -p engine-core --example geology_atlas -- target/terrain-atlas/floodplains 1122 263 20261209
python -X utf8 tools/visual-reference/geology_atlas.py target/terrain-atlas/floodplains
```

## 方块检查场

打开 `worlds/block-gallery-review-2026-12-09.sqlite3`，沿出生点正前方的长廊检查各排方块。 [方块编号、坐标和图卡索引](artifacts/runs/block-gallery-review-2026-12-09/index.md)

```powershell
.\target\release\engine-client.exe --world worlds/block-gallery-review-2026-12-09.sqlite3 --resource-pack 26.3 ../references/minecraft-26.3/client.jar
```

编号 `00` 到 `86` 覆盖所有已注册方块状态，含空气。`V01` 到 `V12` 用于核对朝向、开合与相邻连接，`W0` 到 `W7` 展示小麦八阶段。图卡取自固定 Tick 的 DX12 帧。可玩存档里的作物和开合状态会随时间推进。

本轮检查后对齐漏斗的凹口和出口朝向、树叶边缘与密集树冠的面剔除、玻璃板按邻格连接，以及小麦八阶段和耕地高度。水与岩浆的横向液面高度重新映射为较小的渐进落差，垂直落差仍按流体堆叠处理。 [首次检查图卡](artifacts/runs/block-gallery-2026-12-09/index.md) · [同机位复拍](artifacts/runs/block-gallery-review-2026-12-09/index.md)

## 双版本行为与原生玩法回归

运行 `python tools/vanilla-reference/compare.py` 可重测官方 1.12.2 和 26.3 服务端 JAR 的三个几何样本。两版均得到负坐标向下取整、接触边界及命中南面的相同结果。26.3 的官方原件和清单在 [本地参考目录](../references/minecraft-26.3/26.3.json)，探针直接调用两版数学与碰撞类。

原生玩法支持按住左键挖掘，并在完成时核对命中位置和方块状态。采集工具在动作成功后磨损，掉落再捡回时保留耐久。跌落和饥饿可扣生命，死亡一次性掉落背包内容。点击 **Respawn** 会寻找有支撑且空间足够的重生位置，机器继续运行。

- **出料箱。** 把箱放在炉子东侧，每 8 Tick 最多接收一枚铁锭。对准箱后点击 Collect 或按 R 收取。箱满或源机器卸载时保留物料。SQLite 重开继续按原冷却转移。
- **沙与水。** 支撑移除后，沙块按持久化定时任务下落。制作并放置泉源可产生有限浅水，移除泉源则排空。浅水可通行并减慢步速，跨分段传播使用同一套邻居规则。
- **信号。** 制作信号开关、信号线和执行器。对准开关点击 Interact 或按 E 切换。信号逐 Tick 传播、衰减，执行器仅在通电上升沿向东推动一格，目标被玩家或物体挡住时保持状态。等待中的信号可存档恢复，执行器只动作一次。
- **昼夜和天气。** 世界种子与 Tick 决定晴朗或阴天和光照变化，重开后状态可复现。当前效果作用于天空和日光。作物用绑定世界种子和位置的定时抽样更新，名义成熟时长保持 P2 的 480 Tick。
- **合成余料。** 原生杯可从泉源接水，制作麦粥会返还空杯。产物和余料一起放得下才消耗材料，可在配方面板查看返还物及数量。

[生存与存档回归](engine/store/tests/survival_route.rs) · [双版本对照工具](tools/vanilla-reference/compare.py)

现行对齐盘点记录了采集距离、复杂方块碰撞、通用容器、已登记物品用途和大流体任务队列。世界原型的覆盖口径以正常游戏入口和实测行为为准。 [原版机制对齐盘点](../mc_native_plan_v0.2/delivery/implementation_plan_v0.2.1.md#待对齐的原版机制)

## 基础操作与背包复核

准星命中方块时，屏幕上方显示该方块的图标和名称。箱盖开合时标题始终为 `Chest`。瞄准箱子或漏斗时按住 Shift，可按背包样式查看当前库存。熔炉始终显示蓝、褐、绿三种底色的槽位，依次对应输入、燃料和产物，空槽留空。加工时显示进度。箱子小图标与世界箱体共用网格，漏斗小图标读取资源包的物品贴图。

漏斗网格按 26.3 模型核对了上沿、内腔和出料管比例，侧壁按方块坐标取贴图。漏斗转向后按各面的实际朝向计算明暗，区分侧向管口与斗身。已在 DX12 客户端实拍向下和侧向出料、朝向箱子的管口、箱盖开合与库存、熔炉空产物槽。全工作区 138 项测试通过。 [侧向漏斗对照](artifacts/runs/target-probe-revision-2026-12-09/hopper-side-review.png) · [瞄准提示验收图](artifacts/runs/target-probe-revision-2026-12-09/probe-review.png) · [The One Probe](https://github.com/McJtyMods/TheOneProbe) · [WTHIT](https://github.com/badasintended/wthit)

### 方块放置与单箱库存

右键箱子打开 27 格库存，按 `Esc` 或 `E` 关盖。库存和玩家背包共用点取、拆分、快捷转移和拖动分配规则。旧存档的铁锭迁入第一格，漏斗与熔炉自动入箱沿用同一份库存。按住 `Shift` 并持可放置物右键，直接走相邻格的放置检查。漏斗贴方块上表面或底面时都向下出料，贴侧面时出口朝向被点的方块。

放置可替换短草。玩家身体、成熟或未成熟的小麦以及已占位的非替换方块会阻挡放置，失败保留手中数量。DX12 中通过实际按键及鼠标操作检查了放置、箱子存取与拆分、关闭界面时清理光标库存。上方瞄准提示采用更大的物品图标和更小的数量字。全工作区 142 项测试通过。 [箱子界面](artifacts/runs/chest-gameplay-2026-12-09/chest-inventory-review.png) · [上方提示](artifacts/runs/chest-gameplay-2026-12-09/chest-probe-review.png) · [实机结果](artifacts/runs/chest-gameplay-2026-12-09/verified.json)

箱子上方提示按非空堆叠紧凑排列。打开箱子时，27 格库存和随附的背包、快捷栏都使用方角。组内格距为 3 逻辑像素，箱子库存与背包之间留 5 像素并在中央画分隔线，背包与快捷栏之间留 6 像素。实机检查了稀疏库存、格缝点击、分组缝点击与物品存取。全工作区 143 项测试通过。 [间距与分隔线实拍](artifacts/runs/chest-spacing-2026-12-09/chest-spacing-review.png) · [空箱提示实拍](artifacts/runs/chest-layout-2026-12-09/chest-layout-review.png)

个人背包和工作台的装备栏与下方物品格的左边缘对齐，合成结果格与右边缘对齐。人物以眼睛高度为基准跟随光标的左右和上下方向。DX12 实机在调整后的槽位穿上头盔、放入原木并取出四块木板。 [背包布局实拍](artifacts/runs/inventory-distance-2026-12-10/inventory-panel.png) · [视线跟随对照](artifacts/runs/inventory-distance-2026-12-10/gaze-comparison.png)

正手选中框只在游戏画面底部的快捷栏绘制。立体边沿独立叠在槽位和物品之间，数字键直接跳到对应槽位，滚轮立即切换手持物并让框在 130 毫秒内滑到目标。实机逐帧核对了滚轮的中间位置、数字键跳转以及背包和箱子内的槽位。全工作区 145 项测试通过。 [快捷栏绘制参照](../references/minecraft-1.12.2/sources/client/net/minecraft/client/gui/GuiIngame.java#L430) · [画面对照](artifacts/runs/hotbar-selection-2026-12-10/hotbar-review.png) · [滚轮与数字键实拍](artifacts/runs/hotbar-selection-2026-12-10/hotbar-live.mp4)

本次对照 26.3，将 E 键背包收紧为 176×166 逻辑像素，格内区域 16×16、步距 18。游戏内快捷栏贴底居中，底板为 182×22、步距 20，正手选中框为 24×23。悬停时先提亮槽底，再在物品外绘制四角标记。滚轮沿用 130 毫秒滑动，数字键即时跳格。已在 DX12 窗口核对背包、悬停提示、数字键和滚轮切换，全工作区 174 项测试通过。 [背包实拍](artifacts/runs/inventory-style-2026-12-10/pack-hover.jpeg) · [快捷栏实拍](artifacts/runs/inventory-style-2026-12-10/hotbar.jpeg) · [差异与代码入口](../mc_native_plan_v0.2/delivery/implementation_plan_v0.2.1.md#背包快捷栏和容器材质)

地面拾取进入空快捷格时，图标短暂上抬并伸缩。拾取并入已有堆叠时，数量轻跳后回到底部锚点。两种反馈都在 250 毫秒内收回。DX12 实机从空槽拾取 1 块木板，再拾取 3 块并成 4。全工作区 193 项测试通过。 [两种反馈实拍](artifacts/runs/hotbar-pickup-2026-12-10/pickup-review.png) · [拾取录像](artifacts/runs/hotbar-pickup-2026-12-10/pickup.mp4)

随身背包与底部快捷栏的物品图标对齐 26.3 的 16×16 逻辑像素绘制框。平面物品与方块预览共用该绘制框，按各自图案和模型显示。快捷栏的图标与数量分别应用已有的拾取动画。 [原版图标与槽位依据](../mc_native_plan_v0.2/research/03_source_audit.md#原版物品栏界面与资源) · [项目绘制](engine/client/src/hud.rs)

随身背包槽框在 16×16 内格四边各留 1 逻辑像素，外框与槽距均为 18。随身背包与底部快捷栏的数量按物品图标右下角对齐。已磨损物品的耐久条从图标左侧第 2、顶部第 13 逻辑像素开始，黑底为 13×2，顶行按余量着色。主线验收用剩余 30/131 耐久的石镐和 32 块煤做了 DX12 实拍复核。 [前后对照](artifacts/runs/inventory-decoration-26.3-4691e9f/slot-comparison.png) · [测量记录](artifacts/runs/inventory-decoration-26.3-4691e9f/verified.json)

普通右键打开熔炉面板，输入和燃料槽可暂存任意物品，产物槽只供取出。面板读取实际火焰和加工进度。开工检查配方、可用燃料及产物容量，当前配方为铁矿到铁锭。背包面板四边各收进 5 逻辑像素。DX12 实机验证了普通右键保留手持物、无效材料与燃料保留、产物槽拒绝放入、铁矿加工、取锭及存档重开。全工作区 146 项测试通过。 [熔炉界面](artifacts/runs/furnace-screen-2026-12-10/processing-review.png) · [背包边距](artifacts/runs/furnace-screen-2026-12-10/player-pack-review.png) · [验收记录](artifacts/runs/furnace-screen-2026-12-10/verified.json)

熔炉槽位用颜色和位置区分。火焰旁显示当前燃料剩余燃烧秒数，箭头下方显示当批进度百分比。实机核对了待机零值和加工时两项读数的变化。 [加工读数实拍](artifacts/runs/furnace-readouts-2026-12-10/burn-review-crop.png)

### 跳跃与 F3 调试信息

以普通干地同高度起落为样本，起跳首 Tick 位移由 0.29 格改为 0.42 格，最高点从 1.20 格改为约 1.25 格，滞空由 16 Tick 缩到 12 Tick。1.12.2 的抬升、重力和阻尼可在 `EntityLivingBase` 核对，26.3 客户端的 `Attributes` 和 `LivingEntity` 字节码给出同样的对应基准。冲刺跳带前冲，空中松键后保留逐渐衰减的惯性。存档可接续半空中的运动。 [1.12.2 起跳](../references/minecraft-1.12.2/sources/client/net/minecraft/entity/EntityLivingBase.java#L1393) · [1.12.2 空中移动](../references/minecraft-1.12.2/sources/client/net/minecraft/entity/EntityLivingBase.java#L1486) · [逐 Tick 实拍数据](artifacts/runs/jump-debug-2026-12-10/verified.json)

普通生存窗口默认收起监视面板，F3 开关坐标、朝向、帧时间、FPS、世界 Tick 和单步耗时。游戏操作反馈在底部短暂显示。显式开启的实验场默认显示诊断，暂停时 F3 保持单步。DX12 实测同一窗口开关以及 12 次暂停逐 Tick 跳跃，全工作区 149 项测试通过。 [调试界面对照](artifacts/runs/jump-debug-2026-12-10/debug-review.png) · [暂停在跳跃最高处](artifacts/runs/jump-debug-2026-12-10/paused-frame.png)

鼠标采掘和放置使用该 Tick 开始时的瞄准姿态，对当前世界重做命中检查。放置用移动后的玩家包围盒判断占位。实机覆盖了空中 A/D 横移，以及起跳前后鼠标左键采掘和右键放置。 [跳跃输入回归](artifacts/runs/airborne-input-2026-12-10/verified.json)

### 冰面惯性

普通冰的摩擦系数为 0.98，普通地面为 0.60。乘以 0.91 的基础水平阻尼后，每 Tick 保留的速度分别为 89.18% 和 54.6%。冰上的输入推力按摩擦系数的立方反比计算，离开冰面后按普通地面阻尼消退。26.3 按脚下半格的位置查摩擦，薄雪覆盖的冰沿用冰面的摩擦。保存重开可延续滑行。 [1.12.2 冰块参数](../references/minecraft-1.12.2/sources/client/net/minecraft/block/BlockIce.java#L24) · [1.12.2 移动公式](../references/minecraft-1.12.2/sources/client/net/minecraft/client/entity/EntityLivingBase.java#L1478) · [26.3 本地客户端](../references/minecraft-26.3/client.jar)

DX12 实机在平直冰面上从静止前进 40 Tick，移动约 6.62 格，松开后再滑约 1.67 格。原版公式给出相同的滑行距离，按反向键后第 7 Tick 开始往回移动。实机核对了冰面接普通地面后的减速。全工作区 172 项测试通过。 [跑道录像](artifacts/runs/ice-inertia-2026-12-10/ice-runway.mp4) · [实测记录](artifacts/runs/ice-inertia-2026-12-10/verified.json)

### 台阶

自动迈步上限按 1.12.2 和 26.3 取 0.6 格。水平移动遇阻时，按碰撞面的实际高度尝试抬步，并采用能走得更远、有实际落脚点的路径。半砖可以在步行、斜向疾跑和潜行时自动迈上。上台阶的第一人称视点用约 100 毫秒过渡，下台阶沿重力落下。 [1.12.2 迈步上限](../references/minecraft-1.12.2/sources/client/net/minecraft/entity/EntityLivingBase.java#L169) · [1.12.2 碰撞路径](../references/minecraft-1.12.2/sources/client/net/minecraft/entity/Entity.java#L608) · [26.3 本地客户端](../references/minecraft-26.3/client.jar)

台阶回归覆盖斜向疾跑、短坎下的头部空间、整格阻挡、潜行边缘和半格下落。DX12 跑道分别验收水平位移、高度和连续上下台阶。全工作区 178 项测试通过。 [跑道录像](artifacts/runs/step-course-2026-12-10/step-course.mp4) · [实测记录](artifacts/runs/step-course-2026-12-10/verified.json)

### 方块、脚步、水声与背景音乐

方块状态从 26.3 材质表读取脚步、落地、敲击、破坏和放置音。运行 `python tools/vanilla-reference/prepare-world-audio.py` 在当前 worktree 准备音效和 32 首主世界音乐。本地音效映射写入 `target/reference-assets/world-audio`，短音效预解码后通过默认输出设备播放。脚步按真实水平位移累计，跨材质时按当下的支撑方块选音。短跳落地只播放一次。 [音源准备脚本](tools/vanilla-reference/prepare-world-audio.py)

DX12 实机完成三种材质间的步行、疾跑和短跳，Windows 进程回环录音核对了音色切换与每种材质各一次的落地声。全工作区 194 项测试通过。 [实机试听](artifacts/runs/footsteps-2026-12-10/footsteps-review.mp4) · [触发记录](artifacts/runs/footsteps-2026-12-10/verified.json)

原版音效资源、触发入口及动态条件的核对状态可查 [26.3 音效目录](../mc_native_plan_v0.2/research/vanilla_sounds_26.3.md)。

敲击从开始挖掘起每 4 Tick 播放，破坏与放置在实际提交后播放。水声根据真实入水、水平游动和眼睛浸没状态触发，出水时淡出水下背景。附近有流动水时会抽样播放有距离衰减的水声。 [方块敲击与挖放实录](artifacts/runs/world-audio-2026-12-10/blocks-review.mp4) · [多材质和水声实录](artifacts/runs/world-audio-2026-12-10/water-review.mp4)

同一段原木采掘的进程级录音识别出 15 次敲击、一次破坏与随后的一次玻璃放置。水路录音核对了沙地、沙砾、潜入和出水。全工作区 197 项测试通过。 [实机记录](artifacts/runs/world-audio-2026-12-10/verified.json)

方块状态表包含 17 组放置采样和 18 组破坏采样。玻璃放置使用石质音，破坏使用独立碎裂声。手动扑灭火焰走 26.3 的灭火事件。播种成功后按刚写入的作物状态播放种植声。DX12 回环录音复核了玻璃、木板、沙、铁块、铜块、土和草的放置，以及玻璃碎裂、手动灭火、播种和作物破坏。 [实机记录](artifacts/runs/placement-break-music-2026-12-10/verified.json)

生存世界按 26.3 `music.game` 的权重抽曲，进世界后约三秒开始第一首，曲间留 10–20 分钟，连续两首选不同曲目。音乐使用单独的音量并按需流式解码，随世界退出停止。首曲已在进程音频中与原版采样对照核验。 [首曲实测](artifacts/runs/placement-break-music-2026-12-10/verified.json)

### 日常交互音效与受伤反馈

手持生水杯、熟水杯、牛奶杯或水袋，对空按住右键饮一份。水袋与水杯分持双手时优先倒水。右键提前松开不会扣水。岸边空手直接喝生水。饮用只在模拟确认成功后发出一次 `SoundCue::Drink`，取水沿用取水声。用 `cargo test --release --locked -p engine-store --test drinking` 复查实际份量、容器返还和声音事件，用 `cargo test --release --locked -p engine-client drinking` 复查手部动作和输入。

饮用音走玩家音量。26.3 的 `Consumables.defaultDrink` 对应 `entity.generic.drink`，样本为 `random/drink.ogg`，见[事件入口](../mc_native_plan_v0.2/research/vanilla_sound_26.3/code_references.csv)和[声音索引](../mc_native_plan_v0.2/research/vanilla_sound_26.3/ogg_assets.csv)。运行时优先用现有 world-audio 清单。构建时可从 26.3 本机 `assets/world-audio` 或 `assets/objects` 读取索引 34 这条样本，或由美术提供可替换的 `MC_Pixel_Studio/assets/engine/audio/drink.ogg`。构建不下载音频。两处都缺样本时保留动作，饮用静音。

**Esc → 音量**可调主音量、背景音乐、环境音效、方块与装置、玩家音效、生物音效和界面提示。拖动滑块或用左右键调整，从 0% 静音到 100%，修改立即应用并保存到试玩目录的 `worlds/demo-video.json`。食材上架音归「方块与装置」。

掉落物距玩家碰撞箱不超过 1.5 格即可拾取，入包的部分伴随拾取声，用约 150 毫秒向玩家飞去。背包只能收下一部分时，余下的物品留在原地。 DX12 验收时，玩家原地拾取距身体中心 1.67 格的纸，再使用居中工作台完成第一件小石工具。 [拾取实录](artifacts/runs/t0-pickup-completion-review/pickup.mp4) · [箭头进度](artifacts/runs/t0-pickup-completion-review/02-crafting-arrow.png) · [完成提示](artifacts/runs/t0-pickup-completion-review/04-task-completed.png)箱盖状态切换才播放开合声。进食期间播放咀嚼，吃完播放完成声。打火石、锄地、杯子取水、倒岩浆、开关和活塞使用 26.3 的对应采样，杯子取水借用水桶取水声。

附近点燃的熔炉、明火和岩浆按距离播放，各类环境声同时保留一个声部。水接触岩浆和扑灭火焰按实际流体反应发声，每类反应设短间隔，避免成片更新同时堆音。菜单和可点击控制按钮播放确认声。伤害按跌落、灼烧、溺水、饥饿和死亡选择音效。

受伤时镜头保持原姿态。屏幕暗角随生命值降低而加深，生命低于 4/20 时边缘逐渐泛红。第一人称手臂和背包中的人物模型在实际扣血时短暂变红，状态条保留受伤损失段。 [实机验证](artifacts/runs/everyday-audio-damage-2026-12-10/verified.json) · [血量对照](artifacts/runs/everyday-audio-damage-2026-12-10/health-comparison.png)

### 大地图与地表记录

按 `M` 打开北朝上的大地图，白色箭头表示玩家位置和朝向。左键拖动，滚轮以鼠标位置为中心缩放，`R` 回到玩家位置。右键添加或编辑标记，左键点击标记可选中，点击侧栏可定位。标记选中时，`E` 编辑，`Enter` 居中，`Delete` 删除。关闭编辑后用 `M` 或 `Esc` 返回游戏。

地图记录玩家半径 48 格内的地表，按方块类型和高差着色。采样优先读取已加载地形，入场时复用渲染已经准备好的地形预览补齐空白，已记录的地图随实际世界刷新。拖动和缩放读取已记录的地表，世界继续按原有规则加载。地表图块、命名标记、备注和当前选中项跟随 SQLite 世界一起保存。旧存档的单点在首次打开时显示为可改名的 Waypoint。侧栏显示选中位置、距离和已探索的地质群系。地质世界实走 16.94 格后，记录的地表从 5,762 列增至 7,907 列。实机核对了拖动位移、缩放锚点和标记重开，工作区 152 项测试通过。 [地图实拍](artifacts/runs/world-map-2026-12-10/map-review.png) · [实机数据](artifacts/runs/world-map-2026-12-10/verified.json) · [Xaero's World Map](https://www.curseforge.com/minecraft/mc-mods/xaeros-world-map) · [JourneyMap 大地图](https://teamjm.github.io/journeymap-docs/latest/client/full-screen-map/)

种子 1122 的实走回放从河岸营地 [8, 17] 前往林地第一块洋葱田 [81, 20]，创建两个中文标记，按营地坐标步行返回。SQLite 重开保留 56 张地图图块、两个标记及两项 T0 结业成果。标记交互参考 JourneyMap，复用现有界面字形，无新增素材。 [路线与重开](artifacts/runs/t0-waypoints-2026-12-10/README.md) · [Farming 定位实拍](artifacts/runs/t0-waypoints-2026-12-10/waypoint-handoff.png) · [JourneyMap 标记管理](https://journeymap.readthedocs.io/en/latest/client/waypoints/)

地图、游戏 HUD 和物品数量采用 DejaVu Sans 矢量字形。正文和粗体数字按实际像素大小栅格化后进入独立字形图集，绘制位置对齐屏幕像素。DX12 实机核对了 1855 × 1190 与 992 × 622 两种窗口尺寸。 [字体实机对照](artifacts/runs/vector-font-2026-12-10/font-review.png) · [字体许可](../MC_Pixel_Studio/assets/engine/DEJAVU-LICENSE.txt)

按 `E` 打开背包。面板包括可随光标转头和转身的三维人物、装备、副手、2×2 合成、27 格主背包和 9 格快捷栏。打开背包后快捷栏在面板内显示。背包采用浅灰面板、灰色凹槽和深色人物预览区，世界快捷栏用深灰底与浅色选中框。配色对照了本地 1.12.2 和 26.3 的界面资源。装备、副手和背包格使用同尺寸。空槽占位与实物共享项目自绘的 16×16 像素轮廓与图标锚点。四件工装采用左右镜像的正视图，体积用成块的亮面、暗面和厚度边缘表达。两只靴子各自有靴筒、鞋头与鞋底。合成格、产出格与物品格同宽，同类图标大小和位置与数量无关。堆叠数字使用 DejaVu Sans 的 32×32 字形与阴影。 [新版装备图标](artifacts/runs/equipment-and-item-scale-2026-12-09/equipment-comparison.png) · [26.3 本地资源](../references/minecraft-26.3/client.jar) · [1.12.2 物品 GUI 渲染与计数](../references/minecraft-1.12.2/sources/client/net/minecraft/client/renderer/RenderItem.java#L258)

左键拿取和放置，右键拆半或放一件，Shift＋左键快速转移。两键按住划过多个格子时按经过顺序转移，同一格只处理一次。键盘 `1–9` 交换指向格与快捷栏。用左键拖过多个槽可均分，右键拖动可逐格放一件。退出面板返还光标与合成格物料，满包时将余量掉在玩家脚边。`F` 交换主副手。装备槽使用测试工装验证归属和存读。

右键工作台打开 3×3 合成。测试配方覆盖原木转木板、木棍、工作台、木石采集工具、熔炉与工装。配料随取出结果提交，旧存档的 36 格顺序保留。普通游玩时滚轮与数字键固定在前 9 格。物品栏图鉴可用 R 查获取、U 查用途。

按住 `Ctrl + W` 或双击 `W` 可冲刺。全身没入水后用同样的操作切换到潜泳，朝视角上浮或下潜。潜泳碰撞高度为 0.6 格，视点距碰撞底部 0.4 格，第一视角加入交替划水。水中按 Space 上浮、Shift 下沉。水源和流水跳过普通方块瞄准，杯子用专用射线取水。旧存档里的测试水源物品按每个一枚铁锭读取，新世界的河水仍按存档生成版本处理。 [原版水域更新](https://feedback.minecraft.net/hc/en-us/articles/360007323492-Minecraft-Java-Edition-1-13-Update-Aquatic) · [存档回归](engine/store/tests/survival_route.rs)

DX12 实机长按左键后核对了水体、掉落物和库存。测试池中直立游和潜泳的近稳态速度分别约为 2.5 和 3.85 格/秒，松开冲刺后恢复直立。全工作区 162 项测试通过。 [潜泳实拍](artifacts/runs/river-swim-2026-12-10/swimming-in-water.png) · [实测记录](artifacts/runs/river-swim-2026-12-10/verified.json)

潜泳手臂的完整划水周期在约 3.85 格/秒时从 0.63 秒延长到约 0.99 秒，移动仍由玩家游泳逻辑驱动。

两种镐、斧、锹依材料和用途区分采集速度，手中工具可显示耐久。HUD 显示生命、饥饿和空气，水下消耗空气。世界时钟控制昼夜天空、日月位置及星光。 [日夜对照](artifacts/runs/core-alignment-2026-12-09/day-cycle.png)

### 人物状态框架

角色状态由生存层记录类型和可选的到期 Tick。相同类型刷新时长，存档重开继续使用世界时间。当前只有用于渲染验收的「测试状态」。平时在生命和饱食信息上方显示一排紧凑图标，打开随身背包后在面板正下方显示名称和剩余秒数。右栏属于物品目录，左栏预留给获取方式与用途。 [角色状态设计](../mc_native_plan_v0.2/gameplay/M01_classic_world.md#角色状态框架) · [物品查询布局](../mc_native_plan_v0.2/gameplay/M12_inventory_catalog_sidebar.md#7-左侧物品查询界面)

启动调试世界后，可以向该会话注入 120 秒测试状态。用 `control list` 查会话，`status` 返回现有状态与剩余 Tick，`status-preview 0` 清除测试状态。

```powershell
& .\target\release\engine-client.exe --runtime-lab --world 'artifacts/runs/player-status-review.sqlite3' --debug
& .\target\release\engine-client.exe control --session <ID> status-preview 2400
```

DX12 在 1855×1190 和 984×748 两种窗口确认了位置、打开背包时计时和到期消失。状态生命周期、SQLite 重开及侧栏边界通过全工作区 235 项串行测试。 [局内](artifacts/runs/player-status/dx12-layout/world.png) · [窄窗背包](artifacts/runs/player-status/dx12-layout/backpack-narrow.png) · [带占位的测试存档](artifacts/runs/player-status/dx12-layout/preview-active.sqlite3) · [测试日志](artifacts/runs/player-status/workspace-tests-serial.log)

### 人物与第一视角动作

#### 人物比例、像素蒙皮与外观预设

启动器在 **Player skin** 一栏切换 Explorer、Prospector、Technician 和已安装的 Steve。启动器和生存世界均可按 **F12** 切换，背包打开时也可以换肤。背包、第一人称手臂和世界人物共用当前蒙皮。按 **F11** 循环第一人称、后方第三人称和正面第三人称。第三人称约离人物四格，镜头遇实心方块时收近，角色步态和双手动作来自现有呈现状态。**F5** 保存世界。

以 1.12.2 `ModelBiped` 的头身比、肩和髋部枢轴，以及背包实体呈现为参照。新人物的头高约占站姿总高的四分之一，皮肤负责脸、发际、布料、背带和鞋底细节。使用 Kenney *Blocky Characters 2.0* 的 `m`、`a`、`j` 三款源蒙皮，经源 OBJ 的 UV 分面取样为 16×16 点采样图层，再映射到项目关节。随客户端附 CC0 说明。 [原版比例参照](../references/minecraft-1.12.2/sources/client/net/minecraft/client/model/ModelBiped.java#L33) · [素材与许可](https://kenney.nl/assets/blocky-characters?part=8f439601-d90d-474e-a577-ca1787eeda8a) · [转换脚本](tools/visual-reference/prepare-player-texture.py) · [随包署名](../MC_Pixel_Studio/assets/engine/PLAYER-WORKWEAR-CC0.txt)

```powershell
cargo build --locked -p engine-client
& .\target\debug\engine-client.exe --world worlds\player-review.sqlite3 --perspective rear --player-skin explorer
# 从已存在的存档捕获固定画面
& .\target\debug\engine-client.exe --world worlds\player-review.sqlite3 --perspective front --player-skin technician --capture-frame target\player-technician.png
cargo test --locked -p engine-client rear_camera_stays_in_front_of_a_wall_and_front_camera_faces_the_player
```

DX12 使用同源存档复查了主线背包、三款预设的背包切换、第一人称手臂和前后第三人称。 [主线背包](artifacts/runs/player-appearance-2026-12-10/inventory-main-before.png) · [新背包](artifacts/runs/player-appearance-2026-12-10/inventory-explorer.png) · [第三人称正面](artifacts/runs/player-appearance-2026-12-10/explorer-front.png) · [第三人称背面](artifacts/runs/player-appearance-2026-12-10/explorer-rear.png)

`--player-skin steve` 直接选用 Steve。把用户提供的 Steve PNG 放在游戏工作目录的 `skins/steve.png`，或 Windows 的 `%LOCALAPPDATA%\NativeSandbox\skins\steve.png`，客户端启动时会把它登记为 Steve。

`--player-skin` 也接受其他本地 PNG 路径。客户端会在本次启动时选中它，并以文件名作为单独一项加入 F12 循环。导入读取经典宽臂布局的基础层，接受 64×64 或此尺寸的整数倍，最大 1024×1024。材质重载时保留已经登记的两张本地蒙皮。 [项目资产使用规则](../mc_native_plan_v0.2/01_requirements.md#资产使用)

```powershell
cargo build --locked -p engine-client
& .\target\debug\engine-client.exe --runtime-lab --world 'artifacts/runs/steve-review.sqlite3' --view-radius 1 --render-radius 2 --perspective front --player-skin steve
cargo test --locked -p engine-client player_skin
```

DX12 在同一会话检查了四种预设和单独导入的 PNG，覆盖背包、第一人称手臂、前后第三人称、材质重载与 F5 保存。另从启动器选中 Steve 进入世界，F12 切回 Explorer 后，返回启动器会显示当前选择。 [Steve 实拍](artifacts/runs/steve-preset/steve-capture.png) · [同会话切换记录](artifacts/runs/steve-preset/dx12-v2/verified.json) · [启动器记录](artifacts/runs/steve-preset/launcher-review/launcher/verified.json)

背包模型和第一视角共用上臂、肘、前臂、手和持物模型。第一视角按手腕关节定位持物，两只手独立处理姿态和换物。待机时空副手收起。走跑节奏由实际位移驱动，冲刺视野平滑增宽，潜行、跳落、液体内的浮动和转视角分别使用实际运行状态。采集挥动有收臂、挥出、回位三个阶段，放置和投掷使用短促的伸手动作。换物在手落到最低时交接，快速切换会从当前姿态衔接。右键先处理可交互的目标，再按主手、副手顺序找适用物品。进食用抬手、连续进食和收手对应 32 Tick，提前松开右键、切换所选物品或打开面板会中止。 [人物模型](engine/client/src/actor.rs) · [第一视角复核图](artifacts/runs/hand-and-equipment-2026-12-09/first-person.png)

1.12.2 对照了背包实体随鼠标转向、基础人物关节、独立主副手换物和挥手时长。26.3 核对了 `InventoryScreen`、`HumanoidModel`、`FirstPersonHandsAndItems` 与对应渲染类中的状态结构。人物外形和动作曲线由本项目实现，参考动作增强模组跨视角共用动作状态的做法。 [1.12.2 背包实体](../references/minecraft-1.12.2/sources/client/net/minecraft/client/gui/inventory/GuiInventory.java#L92) · [1.12.2 持物渲染](../references/minecraft-1.12.2/sources/client/net/minecraft/client/renderer/ItemRenderer.java#L260) · [Not Enough Animations](https://github.com/tr7zw/NotEnoughAnimations) · [First Person Model](https://github.com/tr7zw/FirstPersonModel)

第一人称持石镐和打火石走独立的物品绘制。网格按贴图轮廓生成正面、背面和侧边。取 26.3 `handheld` 和 `generated` 的持物旋转作基准，保留原版挥击的位移与转动顺序，并按本项目的视口调整比例和位置。已在 Windows DX12 核对石镐的待机、挥动和回位，以及打火石挥动点火。 [原版持物分支](../references/minecraft-1.12.2/sources/client/net/minecraft/client/renderer/ItemRenderer.java#L297) · [挥镐录像](artifacts/runs/held-pick-2026-12-10/pick-framed-swing.mp4) · [打火石录像](artifacts/runs/fire-faces-2026-12-10/igniter-use.mp4)

Windows DX12 实机跑通了合成四块木板、打开 3×3 工作台、主手持镐时用副手放置、采集、交换主副手、走跑蹲跳。进食测试的饥饿值从 13 出发，提前松开后仍为 13，完成后变为 18。全工作区 121 项测试通过。 [动作录屏](artifacts/runs/player-alignment-2026-12-09/actions.mp4) · [3×3 工作台](artifacts/runs/player-alignment-2026-12-09/workbench.png) · [实机记录](artifacts/runs/player-alignment-2026-12-09/verified.json)

本轮在实际窗口中重新穿戴四件工装，另回放主副手放置、采集、换物、进食、投掷、丢弃、潜行、跳跃、冲刺和水中上浮。Windows DX12 实机核对了装备、库存与位置，全工作区 128 项测试通过。 [第一视角动作复拍](artifacts/runs/hand-and-equipment-2026-12-09/first-person-actions.mp4) · [实机记录](artifacts/runs/hand-and-equipment-2026-12-09/verified.json)

水面以渲染相机的眼睛位置切换视效。眼睛浸水时，世界、近处手部和远景改用水下光色及距离雾，呼吸条在满值时也显示，旁边只标剩余秒数。出水后的恢复阶段仍保留呼吸条。血量与饱食数值在各自条旁显示，健康度和水分度在上方预留空轨道。进食对照原版的抬手、转动和连续起伏，在咬食阶段把食物移到视角中央，手臂跟随握点。 [水下与出水录像](artifacts/runs/water-equipment-impact-2026-12-09/submerge-and-surface.mp4) · [进食与投石录像](artifacts/runs/water-equipment-impact-2026-12-09/impact-and-eat.mp4) · [1.12.2 水下雾](../references/minecraft-1.12.2/sources/client/net/minecraft/client/renderer/EntityRenderer.java#L1683) · [1.12.2 进食路径](../references/minecraft-1.12.2/sources/client/net/minecraft/client/renderer/ItemRenderer.java#L229)

1.12.2 的 `transformEatFirstPerson` 和 26.3 的 `applyEatTransform` 都用剩余使用时间驱动物品的快速位移、转动和咬合起伏。常见食物走物品渲染分支。原生实现先把食物定位到靠近镜头中央的嘴边，再从肩部与握点求解肘点，使肘保持在外侧、前臂折向嘴边。 [主副手进食复拍](artifacts/runs/eating-arm-fold-2026-12-09/eating-both-hands.mp4) · [1.12.2 进食变换](../references/minecraft-1.12.2/sources/client/net/minecraft/client/renderer/ItemRenderer.java#L229) · [26.3 本地客户端](../references/minecraft-26.3/client.jar)

普通掉落物和刚离手的丢弃物按前一版尺寸的 80% 渲染，落地模型从底边对齐到地面上方的间距。 [掉落物实拍](artifacts/runs/equipment-and-item-scale-2026-12-09/impact-and-eat.mp4)

采掘掉落物于方块内部随机起点生成，带小幅向上和水平速度，受重力落下并在地面减速，前 10 Tick 为拾取等待期。飞行位置和插值起点跟随存档。已在 DX12 录下从 y=2 方块破坏到 y=1 落地的过程，并核对空中存档恢复及掉落物遇到岩浆。全工作区 158 项测试通过。 [1.12.2 掉落物初速度](../references/minecraft-1.12.2/sources/server/net/minecraft/entity/item/EntityItem.java#L39) · [采掘掉落实拍](artifacts/runs/riverbanks-drop-2026-12-10/mined-drop.mp4)

通用采掘按 26.3 的阈值切换十级裂纹，使用资源包中的 `destroy_stage_0–9`。敲击时在命中面产生细碎屑，完成时按方块形状播出破坏碎屑，完整方块产生 64 片。持续按住时，完成一次计时采掘后等待 5 Tick 再开始下一格。顶部提示在采掘时扩展一行，蓝条沿同一份实际进度从左到右填充。松手或切换目标时旧裂纹和旧进度一起撤下。DX12 对比了空闲提示内的像素，实测原木挖碎后仅产生一个掉落物，邻格原木保留。全工作区 190 项测试通过。 [顶部进度实拍](artifacts/runs/mining-probe-2026-12-10/progress-strip.png) · [完整采掘录像](artifacts/runs/mining-probe-2026-12-10/mining-progress.mp4)

上一轮投掷录像约 8.4 秒的半嵌石块是扫掠命中后停在接触面上的投射物。新的命中结果在接触面外生成掉落物，石块落地后可拾取。旧存档里嵌住的投射物也会就近移到可用的外侧格。 [投石前后对照](artifacts/runs/water-equipment-impact-2026-12-09/impact-comparison.png)

按 `Q` 从视线下方丢出一件物品，初速度沿准星，垂直方向补一个上抛分量。飞行记录随掉落物存档，触地后接回原有的拾取、老化和过期规则。落地物贴近底面浮动，约 6 秒绕竖直轴转一圈。装备图标在等宽槽内稍大一档，并参考原版钻石装备的层次做亮边、暗边和局部高光。DX12 实测以上仰约 18° 丢弃一枚石头，依次经过上升、最高点、下落和落地，沿地面的距离约 5.13 格。全工作区 132 项测试通过。 [斜向上丢弃录像](artifacts/runs/water-equipment-impact-2026-12-09/upward-drop.mp4) · [实机位置记录](artifacts/runs/water-equipment-impact-2026-12-09/verified.json) · [1.12.2 丢弃初速度](../references/minecraft-1.12.2/sources/client/net/minecraft/entity/player/EntityPlayer.java#L577) · [1.12.2 物品旋转](../references/minecraft-1.12.2/sources/client/net/minecraft/client/renderer/entity/RenderEntityItem.java#L36)

丢弃物和投射物现在在相邻两个模拟位置之间插值。触地或命中生成落地物时，用上一位置接上地面姿态。相机、投掷和浮动共用模拟余量计算出的帧间进度。同机位斜抛的四个采样 Tick 中，旧版倒推的上一位置在竖直方向偏移约 0.028–0.032 格。修复前后的模拟位置、速度与落点一致。全工作区 193 项测试通过。 [前后慢放对照](artifacts/runs/throw-interpolation-2026-12-10/throw-comparison.mp4) · [位置核对](artifacts/runs/throw-interpolation-2026-12-10/verified.json)

### 饱食度消耗

饱和度和饱食度现在按动作直接扣除，扣费优先使用饱和度。成本取 26.3 相应耗竭量的四分之一。冲刺每格约 0.025 点，游泳与涉水每格约 0.0025 点，步行与潜行的距离成本为零。普通跳起时扣 0.0125 点，冲刺跳起时扣 0.05 点，成功采掘每次扣 0.00125 点，自然回血也即时计费。存档可保存 0.000025 点的变化，旧存档中尚待结算的耗竭量在读取时折算一次。 [原版比例](../references/minecraft-1.12.2/sources/server/net/minecraft/util/FoodStats.java#L29)

### 状态条、草与掉落物复核

生命和饱食条各有独立外框，数值显示到小数点后一位。饱和度半透明叠在饱食条上，和底层等高。冲刺、涉水消耗和自然回复优先消耗这层储备。受伤时生命条立即更新，浅色损失段短暂停留后收回。首轮视频里偏大的持物和落地起伏已收小，小麦与种子掉落用对应的物品纹理。 [状态条新截图](artifacts/runs/target-outline-2026-12-09/grass.png) · [损血与动作录屏](artifacts/runs/player-feedback-2026-12-09/hud-and-actions.mp4) · [AppleSkin 的饱和度提示](https://github.com/squeek502/AppleSkin) · [Animated health bar](https://modrinth.com/mod/animated-health-bar/)

原录像约 11.2 秒走下工作台，脚下高度从 37 降到 36。约 11.7 秒在草前停留，对应录制脚本松开 W。DX12 新旧版本都从同一张工作台持续按 W，连续穿过 X=6 和 X=7 两格野草，到 X=8.80 时仍在 Y=36。放置方块可就地替换野草。 [原版草的选择范围与通行](../references/minecraft-1.12.2/sources/client/net/minecraft/block/BlockTallGrass.java#L26) · [原版植物的碰撞接口](../references/minecraft-1.12.2/sources/client/net/minecraft/block/BlockBush.java#L73) · [穿草录像](artifacts/runs/player-feedback-2026-12-09/after-grass.mp4) · [位置记录](artifacts/runs/player-feedback-2026-12-09/after-grass-positions.json)

世界描边使用采集射线返回的选择范围，以细暗线标记。草、蕨和灌木用内缩范围，小麦按实际生长阶段选择 1/8 至 1 格高度。26.3 本地服务端实测地面火的范围高 1/16 格，左键命中这层可直接扑灭并清除火的定时任务。实机复拍了野草、地面火和三个小麦阶段，并验证扑灭后存档。全工作区 126 项测试通过。 [DX12 选择范围对照图](artifacts/runs/target-outline-2026-12-09/selection-review.png) · [1.12.2 小麦选择范围](../references/minecraft-1.12.2/sources/client/net/minecraft/block/BlockCrops.java#L19) · [26.3 本地服务端](../references/minecraft-26.3/server.jar)

## 原版资源和视距的首批验证

2026-12-09。在开发目录运行下列命令，可用本地 26.3 参考资源复现固定场景。脚本在 `target/appearance-*` 中创建独立存档，按相同机位、光照和 Tick 0 捕获，截图省去 HUD、准星和选择框。

```powershell
cargo build --locked -p engine-client
python tools/visual-reference/compare.py --vulkan
python tools/vanilla-reference/compare.py --suite hopper
```

客户端唯一支持的外部材质规范为 `--resource-pack 26.3 ZIP`，ZIP 可叠加在显式指定的 `--resource-base ARCHIVE` 上。首批读取八个方块的九个立方体模型变体，覆盖父模型、六面贴图、草侧面叠层、固定气候样本的染色、树叶镂空、熔炉固定朝向的亮灭正面和浅水顶面的动画。当前立方体样本以 16×16 纹理和标准 UV 为范围。项目的默认场景使用自有贴图。项目也可通过 `--capture-frame PNG --world FILE` 捕获指定参考帧。

在调试会话中用 `control resource-reload` 可重新读入配置的 ZIP。实测有效的覆盖包将材质修订由 1 更新至 2，随后坏档案被拒绝并保留修订 2。收敛到 26.3 后重新捕获，DX12 和 Vulkan 输出的 1855×1190 PNG 字节一致。与原版客户端截图的同场景比较仍待测。 [截图脚本](tools/visual-reference/compare.py)

`--render-radius N` 和调试命令 `control render-radius N` 只改变客户端。网格按近处优先生成，视锥外不提交地形绘制。超出视距与一圈保留区后，网格缓存保留 250 ms 供快速返回，并可在重新观察时由当前世界数据重建。两个观察者执行不同视距轨迹后得到同一份模拟快照。

默认水平视距为 12 个分段，即 192 格半径，与 Java 版 26.3 和 1.12.2 的 64 位默认值对齐。1.12.2 的 32 位默认值为 8 个区块，即 128 格半径。26.3 的本地客户端 `Options` 构造器将渲染距离初始化为 12。项目的启动器和命令行共用同一默认值。 [1.12.2 默认值](../references/minecraft-1.12.2/sources/client/net/minecraft/client/settings/GameSettings.java#L207) · [26.3 本地客户端](../references/minecraft-26.3/client.jar) · [DX12 实测记录](artifacts/runs/vanilla-distance-2026-12-10/verified.json)

远景按相机到地形的水平距离渐入同方向的天空色，雾带位于视距末端，宽度介于 8 与 64 格。整段几何进入雾带之外才裁掉。80 格视距样本在约 66 格处保留 54% 的原有天空色差，在约 76 格处保留约 5%，在裁剪范围外与天空像素一致。 [河谷同机位对照](artifacts/runs/distance-mining-2026-12-10/distance-comparison.png) · [DX12 像素采样](artifacts/runs/distance-mining-2026-12-10/verified.json)

白天的晴天与阴天天空色小幅提亮，视距雾使用同一份天空色，夜间和水下仍使用各自的颜色。 [同天气天空对照](artifacts/runs/sky-forest-2026-12-10/sky-comparison.png) · [DX12 像素采样](artifacts/runs/sky-forest-2026-12-10/verified.json)

| 当前实测样本 | 结果 |
|---|---|
| DX12，同一静止调试世界将视距由 4 改为 0 | 网格缓存 25 → 9，画面地形分段 11 → 1，对应顶点缓冲载荷 5,919,936 → 1,820,928 字节。权威地形驻留保持 50 个分段。 |
| 在该世界保存两次，第二次无新编辑 | 首次写 50 个分段。二次写 0 个分段，仍编码 50 个共 416,434 字节。本次同步保存样本约 29 ms。 |
| 两版官方 JAR 的脱离世界漏斗插入 | 空容器、仅末格可合并和满容器分别访问 1、5、5 个槽位，转移与剩余数量守恒。完整漏斗 Tick、捡拾掉落物及 AE2／Create 的同场性能对照留在后续测量。 |

## 游戏运行性能专项

运行性能专项补齐了可重跑窗口 A/B、异步 GPU 时间戳、帧时间长尾和网格阶段采样。透明批次保留已上传几何，光照任务查表读取注册方块的静态光学属性。场景、结果和后续优先级见[运行性能审计](docs/runtime-performance.md)。上游比较与源码阅读范围见[技术参考](docs/runtime-performance-references.md)。

## 26.3 首轮压力测试

在开发目录编译 Release 客户端和测试存档工具，再把结果写入新目录。脚本为每次运行准备独立存档，使用固定 Tick 驱动的视角和移动轨迹。图形测试退出前在该副本保存终态，用于验证视距是否影响模拟。

```powershell
cargo build --release --locked -p engine-client
cargo build --release --locked -p engine-store --example baseline
python -u tools/pressure/run.py artifacts/runs/pressure-next
```

可用 `--group headless|render|combined|long` 单跑一组。本轮已通过 81 项工作区测试、格式检查、严格 Clippy 和两版漏斗探针对照。各场景的实测与原始数据见 [首轮压力测试结果](../mc_native_plan_v0.2/delivery/13_benchmarks.md#2026-12-09-首轮实测)。

## 256／512 方块与 4 GiB 压测

在开发目录使用 Release 客户端和测试存档工具。视距参数采用 16 方块分段为单位，`--view-radius 16 --render-radius 32` 分别配置提交画面与准备网格的水平范围。`--frame-limit 0 --vsync` 使用 FIFO 呈现与显示器刷新节奏。流式世界的远景由独立地形预览提供，未进入模拟邻域的分段可形成客户端网格。旧流式存档使用原有世界边界，新建流式世界的水平范围为 −2048 至 2047。

```powershell
cargo build --release --locked -p engine-client
cargo build --release --locked -p engine-store --example baseline
python -u tools/pressure/run.py artifacts/runs/target-next --group target-sim
python -u tools/pressure/run.py artifacts/runs/target-next --group target --load mixed --count 1000 --seconds 60
python -u tools/pressure/run.py artifacts/runs/target-next --group target --load pile --count 1000 --seconds 240
```

`target` 组对测试进程施加 4 GiB 提交量限制，并用独立存档复测。可选 `animated` 组加入流体，`stream` 组验证远景预览。掉落物以独立存档对象保存水平小数位置，画面由共享实例网格计算浮动。 [验收口径与数据](../mc_native_plan_v0.2/delivery/13_benchmarks.md#256512-方块与-4-gib-联合目标)

4 分钟堆积复测包含各 1,000 个漏斗、熔炉和带独立偏移的浮动掉落物，平均 **165.0 FPS**，快转 P99 **6.52 ms**，提交峰值 **1.26 GiB**。工作区 **86 项测试**、严格 Clippy 与 DX12/Vulkan 固定截图对照均通过。 [堆积复测](artifacts/runs/target-120-2026-12-09-present/target-pile-1000-sync-240/summary.json) · [各组实测](../mc_native_plan_v0.2/delivery/13_benchmarks.md#联合目标阶段实测)

## 方块、掉落物与流体联动

新建实验场提供水源和岩浆源。两种流体共用流动层级、邻居通知和存档队列，岩浆的扩展和退流由延迟队列驱动。水与岩浆源或流动岩浆接触均生成圆石。水从侧面或上方接触时，圆石生成在岩浆格。岩浆向下进入已有水的格子时，在岩浆扩散 Tick 于接收格生成圆石。双方都能进入的空格先接收流体，达到实际接触后才成岩。黑曜石的获取走合成路径，工艺配方待定。 [成岩测试](artifacts/runs/cobblestone-contact/fluid-tests.log) · [256 项 Release 测试](artifacts/runs/cobblestone-contact/workspace-tests.log) · [有限双流体方案](../mc_native_plan_v0.2/architecture/06_simulation.md#有限水与有限岩浆的联合方案)

在开发目录编译 Release 客户端与测试工具，再运行联动组。脚本在预热完成后通过原生地形命令反复放置和拆除闸门、注入两种流体、采集产物与清场。正式采样包含单独统计的更新帧、物品产生、焚毁与过期，以及保存重开核对。

```powershell
cargo build --release --locked -p engine-client
cargo build --release --locked -p engine-store --example baseline
python -u tools/pressure/run.py artifacts/runs/churn-next --group target --load churn --count 1000 --seconds 120
```

修正成岩判定后，128 槽与各 1,000 个熔炉、漏斗、起始掉落物同场测了 120 秒。平均 165.0 FPS，更新帧 P99 为 6.51 ms，保存和复开通过。91 项工作区测试、严格 Clippy 和 DX12/Vulkan 材质对照均通过。 [压测口径与数据](../mc_native_plan_v0.2/delivery/13_benchmarks.md#方块与流体的联动压测)

## 箱盖与数量阶梯

对准现有出料箱按 **E** 切换箱盖，按 **R** 收取铁锭。箱体宽度和合盖高度均为 14/16 格。箱盖用 10 Tick 绕箱体后缘开合，帧间插值，中途反向时从当前角度继续。SQLite 保存朝向和开合进度。客户端用共享箱体模型绘制可见实例。加载 26.3 资源包时，闭合顶面为金棕色，箱盖底面为深棕色，开盖后箱口露出黑色内腔。锁扣阴影与箱盖接缝对齐。

箱体和箱盖的 14 像素宽面保留原始像素间距，消除了图集拉伸造成的单侧黑边加宽。正视截图中，在箱盖和箱体共取三条水平扫描线，左右宽度分别为 21/21、21/21 和 20/20 屏幕像素。 [正视核对帧](target/appearance-_uo5bb2p/26.3-dx12.png)

水按 5 Tick 传播。空旷平地最多扩散七格，遇落口时先向下，并优先流向搜索范围内较近的落口。普通岩浆在平地扩散三格，沿用 30 Tick 调度。相邻分段共用液面交界高度。岩浆和水的侧面流水纹理均按实际液面裁切，避免在浅流侧壁上压缩整张纹理。岩浆仍通过岩浆桶放置，水和岩浆源均拒绝徒手采掘。 [流体实现](engine/core/src/fluid.rs) · [DX12 回放](artifacts/runs/fluid-26.3-spread-2026-12-10/water-and-lava.mp4) · [传播记录](artifacts/runs/fluid-26.3-spread-2026-12-10/verified.json)

打火石可点燃空格，调试命令也可置火。启用 26.3 资源时使用其 `flint_and_steel` 贴图。火焰每 30–39 Tick 检查一次蔓延，直接烧毁与在邻近空格引燃各自按材质与火龄计算。火会照亮周围、烧毁掉落物并使玩家着火。水可以扑灭火，年龄和到期队列随存档保存。 [火焰规则](../mc_native_plan_v0.2/architecture/06_simulation.md#火焰更新)

同一片木板的 DX12 回放中，首次蔓延由点火后 8 Tick 延至 138 Tick。前 5 秒新增火格由 55 格降到 0，之后出现蔓延并验证了水灭。另在实机用打火石点燃首格，核对旧存档中的岩浆桶显示。全工作区 185 项测试通过。 [蔓延计数](artifacts/runs/fire-and-platform-light-2026-12-10/fire-timing.json) · [点火实拍](artifacts/runs/fire-and-platform-light-2026-12-10/ignited-platform.png)

普通火的附着面由邻格计算。下方有实顶面或燃料时向上起火。其余火焰沿可燃侧面或底面显示，选取框随实际附着面变化。最后一个支撑消失时即熄灭。DX12 逐面测试右键点燃和左键扑灭，全工作区 187 项测试通过。 [三种火焰实拍](artifacts/runs/fire-faces-2026-12-10/fire-faces.png) · [操作记录](artifacts/runs/fire-faces-2026-12-10/verified.json)

```powershell
python -u tools/pressure/run.py artifacts/runs/chests-next --group target --load chests --count 1000 --seconds 40
python -u tools/pressure/run.py artifacts/runs/chests-next --group target --load chests --count 1000 --seconds 20 --stress boxes --quantity 100000
python -u tools/visual-reference/record.py artifacts/runs/replay-next
```

数量阶梯用 `--stress boxes|hoppers|drops|fluid` 单独增加一种负载，保留其他联动负载。`fluid` 的 `--quantity` 表示阶梯水域与岩浆区的目标地形面积，报告同时记录实际流体更新量、队列峰值和收尾时的流动格数。 [数量阶梯验收口径](../mc_native_plan_v0.2/delivery/13_benchmarks.md#箱盖联动与数量阶梯)

31 秒的客户端录屏展示箱盖同步与错峰开合、漏斗供矿与熔炼、斜面水流、水和岩浆成岩、采集与掉落物、火势蔓延和水灭。录屏使用固定镜头，联动压测保留行走与快速转向。 [联动实录](artifacts/runs/world-actions-final-borders-2026-12-09/world-replay.mp4)

独立圆石槽将水源放在 `(5,1,8)`，岩浆源放在 `(8,1,8)`。水在 `(6,0,8)` 下泄，圆石在 `(7,1,8)` 形成。用同一资源包可观看 [形成前](artifacts/runs/cobblestone-generator-2026-12-09/before.png)、[成岩](artifacts/runs/cobblestone-generator-2026-12-09/formed.png)、[挖开](artifacts/runs/cobblestone-generator-2026-12-09/harvested.png)和[再生](artifacts/runs/cobblestone-generator-2026-12-09/regrown.png)。四帧由真实模拟与采集命令分别生成。

## 十万格流体队列复测

两组使用同一片 100,489 格流域、各 1,000 个熔炉、漏斗、箱子和起始掉落物，DX12 下保留 256 格视野、512 格网格准备距离和 4 GiB 进程内存上限。每组预热 15 秒、采样 40 秒。停供组在采样第 20 秒开始撤除 4,390 个已布设的流体源，每 Tick 最多撤 64 个。测试保留箱盖和设备负载。

| 工况 | 实际流体改格 | 求值无变化占已取候选 | 结束时就绪／未来到期 | 就绪最长等待 | 快转帧时间 P99 |
|---|---:|---:|---:|---:|---:|
| 持续供流 | 34,329 | 64.5% | 162,529／1,426 | 23.55 秒 | 6.91 ms |
| 中途停供 | 34,493 | 64.2% | 84,496／1,784 | 21.80 秒 | 6.77 ms |

停供全部完成后观察了 16.55 秒，采样结束时仍有 86,280 项。两组各取出 197,652 个候选，没有到期未处理项，等待主要发生在普通就绪队列。两组都未发生流体成岩，并通过读档和物料数量核对。 [持续供流](artifacts/runs/fluid-queue-2026-12-10/target-chests-1000-sync-40-fluid-100000/summary.json) · [停供](artifacts/runs/fluid-queue-2026-12-10/target-chests-1000-sync-40-fluid-100000-stop-20s/summary.json)

移除大流域并保留相同圆石槽和设备负载后，15 秒对照组中发生 110 次成岩，普通就绪最长等待为 1.55 秒。含大流域的两组在同一时间窗均为 0 次成岩。下一项验收关注普通候选的区域公平性和无变化求值，重点核对大流域活跃时独立圆石槽能否恢复进度。 [圆石槽对照](artifacts/runs/fluid-queue-2026-12-10/control-chambers-15/summary.json)

CSV 在每个 Tick 结束时记录普通就绪、等地形、未来到期和已到期四种状态。最长就绪等待取已处理和仍在排队任务的最大值，年龄从开启采样起计算。到期任务的等待从预约 Tick 起算。诊断时间戳只在运行压测时启用，保存世界时沿用原有队列格式。

```powershell
python -u tools/pressure/run.py artifacts/runs/flow-queue-next --group target --load chests --count 1000 --timing sync --seconds 40 --stress fluid --quantity 100000
python -u tools/pressure/run.py artifacts/runs/flow-queue-next --group target --load chests --count 1000 --timing sync --seconds 40 --stress fluid --quantity 100000 --fluid-stop-after 20
```

## 流体通知筛选 A/B

流体邻居通知在入队时跳过实心非流体格，以及上方和水平四邻均已知且没有流体的空气格和火格。未驻留邻域继续走等待与唤醒路径。更新预算为每 Tick 256 个候选，A/B 复用上一节的场景与硬件口径。单槽的成岩前、成岩、采集、再生四个阶段与基线 `0a86376` 的 Tick、地形和队列之外的玩法状态逐项相同。 [小场景对照](artifacts/runs/fluid-notice-2026-12-10/cobblestone-differential/summary.json)

| 工况 | 结束积压 | 实际改格 | 成岩 | 模拟 Tick P99 |
|---|---:|---:|---:|---:|
| 圆石槽对照 | 3,073 → 767 | 6,088 → 8,954 | 110 → 280 | 2.10 → 3.16 ms |
| 十万格持续供流 | 163,955 → 66,308 | 34,329 → 60,219 | 0 → 8 | 3.40 → 4.51 ms |
| 十万格中途停供 | 86,280 → 46,682 | 34,493 → 68,501 | 0 → 8 | 3.64 → 5.60 ms |

各工况各做一次 A/B 采样。持续供流拦下 470,570 次无效通知尝试，最长就绪等待从 23.55 秒缩短到 14.35 秒。两组十万格压力测试均约 164 FPS，快转帧时间 P99 分别为 6.78 和 7.07 ms，停供组峰值落后 1 Tick。筛选后的同一窗口内执行了更多实际流体更新，模拟 Tick 的尾部耗时也增加。 [圆石槽](artifacts/runs/fluid-notice-2026-12-10/control-chambers-15/summary.json) · [持续供流](artifacts/runs/fluid-notice-2026-12-10/target-chests-1000-sync-40-fluid-100000/summary.json) · [中途停供](artifacts/runs/fluid-notice-2026-12-10/target-chests-1000-sync-40-fluid-100000-stop-20s/summary.json)

开源对照中，Lithium 对流体状态判断和计划 Tick 的容器采用更廉价的读取与比较，Paper 对每 Tick 的流体处理量单独设置预算。两点分别作为减少入队前的无效工作、保留可测量预算的参考。 [Lithium 实现说明](https://github.com/CaffeineMC/lithium/blob/develop/lithium-fabric-mixin-config.md) · [Paper 流体 Tick 补丁](https://github.com/PaperMC/Paper/blob/main/paper-server/patches/sources/net/minecraft/server/level/ServerLevel.java.patch)

## 流体区域轮转

普通候选按水平 `16×16` 的调度区域轮转。单次取同一片区域至多八项，片内按入队顺序求值。每 Tick 仍最多求值 256 项，末 64 项优先取普通候选，有余量时让到期任务继续执行。流向、延时和成岩条件沿用原实现。SQLite 仍写入坐标列表，再按列表顺序恢复区域内部队列。 [调度代码](engine/core/src/fluid.rs#L77)

复用 DX12、256 格视野、512 格渲染准备距离和 4 GiB 进程上限。联动场景有 128 个圆石槽和各 1,000 个熔炉、漏斗、箱体及初始掉落物。以下按同一档的候选面积命名，实际搭建面积按方形向上取整。每轮预热 15 秒，A/B 采样 25 秒，较大档采样 40 秒。

| 工况 | 成岩次数 | 平均 FPS | 快转 P99 | Tick P99 | 结束积压 |
|---|---:|---:|---:|---:|---:|
| 3 万格，主线基线 | 82 | 164.1 | 6.93 ms | 3.91 ms | 7,536 |
| 3 万格，区域轮转 | 467 | 163.9 | 7.19 ms | 3.96 ms | 11,281 |
| 6 万格，区域轮转 | 636 | 163.8 | 7.32 ms | 4.14 ms | 34,172 |
| 10 万格，区域轮转 | 441 | 164.1 | 7.40 ms | 4.42 ms | 75,168 |

3 万格逐格轮转的试验版有 473 次成岩，快转 P99 达到 11.29 ms，最大网格上传耗时为 7.83 ms。改为八项一批后，快转 P99 回到目标以内。3 万格基线的最后一次成岩在 Tick 500，最终版推进到 Tick 799，采样结束是 Tick 800。6 万和 10 万格的最后一次成岩在 Tick 1075 和 1085，采样结束是 Tick 1100。三档最终版均无模拟 Tick 积压，均通过存档重开与物料核对。 [3 万基线](artifacts/runs/fluid-fairness-before/target-chests-1000-sync-25-fluid-30000/summary.json) · [逐格试验](artifacts/runs/fluid-fairness-after/target-chests-1000-sync-25-fluid-30000/summary.json) · [3 万复测](artifacts/runs/fluid-fairness-batch8/target-chests-1000-sync-25-fluid-30000/summary.json) · [6 万复测](artifacts/runs/fluid-fairness-batch8/target-chests-1000-sync-40-fluid-60000/summary.json) · [10 万复测](artifacts/runs/fluid-fairness-batch8/target-chests-1000-sync-40-fluid-100000/summary.json)

10 万格为现有压测入口的最高档。实际面积 100,489 格，进程提交峰值约 1.54 GiB。普通队列最大等待为 23.70 秒，大水域的处理量仍受预算约束。这个结果确认了该档的呈现、模拟 Tick 和独立圆石槽进度，持续水域的排空需结合停供样本判断。

3 万格停供 A/B 在采样第 20 秒开始撤除 2,252 个源格，撤完后都观察了 18.2 秒。期末积压从基线的 25,092 项变为 25,652 项，两组都还在退水。区域轮转在整段采样的成岩次数为 445，基线为 98。全程帧间隔 P99 从 7.28 ms 变为 7.66 ms，快转 P99 从 7.20 ms 变为 8.84 ms，超过 8.33 ms 门槛。两组模拟 Tick 均无积压。 [停供基线](artifacts/runs/fluid-fairness-before/target-chests-1000-sync-40-fluid-30000-stop-20s/summary.json) · [停供复测](artifacts/runs/fluid-fairness-batch8/target-chests-1000-sync-40-fluid-30000-stop-20s/summary.json)

```powershell
cargo build --release --locked -p engine-client
cargo build --release --locked -p engine-store --example baseline
python -X utf8 tools/pressure/run.py artifacts/runs/fluid-fairness-recheck --group target --load chests --count 1000 --timing sync --seconds 40 --stress fluid --quantity 100000
```

## 流体落口搜索与邻面供给

落口搜索逐层访问可达位置，同一最短距离上的入口方向合并为方向掩码。水和岩浆各用原有搜索范围，平底全无落口时保留可流通的侧面。比较测试覆盖两种流体、障碍、平底及并列路径。只改搜索的回放与基线使用相同动作，SQLite 世界元数据和全部 5,244 个分段一致。 [搜索实现](engine/core/src/fluid.rs#L751)

一个正在处理的格可以缓存上方与四侧的邻面供给。方块修改时直接发布新值，源格撤除时只清除对应面的供给，液位继续使用有效的最强侧向输入。坡面仍用相邻液位算同一个角点。打开较远的落口或更改支撑时，唤醒搜索范围内的流体接收格。分段装卸会清除可重建的邻面缓存，存档继续保存权威格状态和任务坐标。 [供给实现](engine/core/src/fluid.rs#L23) · [地形更新](engine/core/src/survival.rs#L2145) · [坡面角点](engine/client/src/mesh.rs#L879)

3 万格停供复测沿用 15 秒预热、40 秒采样、2,252 个源格，以及撤完源格后 18.2 秒的观察窗。

| 实现 | 每 Tick 候选上限 | Tick P99 | 快转 P99 | 期末积压 | 期末流动液体格 |
|---|---:|---:|---:|---:|---:|
| 区域轮转基线 | 256 | 6.00 ms | 8.84 ms | 25,652 | 25,815 |
| 有界去重搜索 | 256 | 2.42 ms | 6.78 ms | 25,652 | 25,815 |
| 去重搜索与邻面供给 | 256 | 2.85 ms | 6.82 ms | 25,626 | 25,902 |
| 去重搜索与邻面供给 | 512 | 3.27 ms | 6.77 ms | 17,329 | 13,412 |
| 去重搜索与邻面供给 | 1,024 | 5.71 ms | 7.20 ms | 0 | 0 |

1,024 项的停供组在撤完最后一个源格后第 259 Tick 排空队列，用时 12.95 秒。期末流动水和流动岩浆均为零。 [旧版停供](artifacts/runs/fluid-fairness-batch8/target-chests-1000-sync-40-fluid-30000-stop-20s/summary.json) · [只改搜索](artifacts/runs/fluid-outlet-search/outlets-only/target-chests-1000-sync-40-fluid-30000-stop-20s/summary.json) · [邻面供给 256](artifacts/runs/fluid-outlet-search/offers-256/target-chests-1000-sync-40-fluid-30000-stop-20s/summary.json) · [邻面供给 512](artifacts/runs/fluid-outlet-search/offers-512/target-chests-1000-sync-40-fluid-30000-stop-20s/summary.json) · [邻面供给 1,024](artifacts/runs/fluid-outlet-search/offers-1024/target-chests-1000-sync-40-fluid-30000-stop-20s/summary.json)

10 万格持续供流的同口径回放采用 1,024 项预算，平均 163.4 FPS，快转 P99 为 7.35 ms，Tick P99 为 4.52 ms。相比 256 项的区域轮转基线，期末积压从 75,168 项降到 10,672 项，最久就绪等待从 23.70 秒降至 0.80 秒。两场景均通过物料核对与存档复开。分支采用 1,024 项作为固定预算，普通候选保留末四分之一。 [10 万格复测](artifacts/runs/fluid-outlet-search/offers-1024/target-chests-1000-sync-40-fluid-100000/summary.json)

## 有限水实验场

固定实验场将水量和进出水口放在独立流体层，SQLite 元数据分别保存现存水量、累计供水、收集出水和薄水裁剪量。地形层保留原来的方块数据。整格使用 128 份整数水量，先分配向下转移，再按相邻格预留后的水位差分配侧向转移。同一 Tick 的所有流入与流出一次提交，液面用真实水量计算共享角点。

开放地面或排水路径上，参与流动后低于 8 份的薄水进入 10 个世界 Tick 的确认窗口。窗口内补到 8 份就取消裁剪，到期仍不足才离开流动层，并将实际扣量记进账本。封闭水池按水量调平，稳定场休眠，供水、地形及截止 Tick 到达时再唤醒。阈值等于整格的 `1/16`，低于阈值的待确认薄水不为耕地补湿。

```powershell
cargo run --release --locked -p engine-store --example finite_water_lab -- artifacts/runs/finite-water-local
cargo build --release --locked -p engine-client
.\target\release\engine-client.exe --world artifacts/runs/finite-water-local/live.sqlite3 --debug --resource-pack 26.3 ../references/minecraft-26.3/client.jar
```

从另一个终端用以下命令停止两路进水、开启有出口池的排水口，并查询水量账本。`water-feed` 的末参数沿用 0 至 8 的档位，每档每 Tick 提供 16 份。`water-outlet` 可设为 `open` 或 `closed`。同时有多个调试会话时，用 `control list` 查询会话并通过 `--session` 选择相应世界。

```powershell
.\target\release\engine-client.exe control water-feed 4 2 9 0
.\target\release\engine-client.exe control water-feed 22 2 9 0
.\target\release\engine-client.exe control water-outlet 9 1 10 open
.\target\release\engine-client.exe control status
```

自动回放同 Tick 从两路送出 32 和 48 份水，合流格收到 80 份。封闭的 16 格各保有 8 份薄水，开口后 48 Tick 全部退去，出口收集 58 份，薄层裁剪 70 份。另一对池子中，有出口侧开闸后 139 Tick 排空，封闭侧保持 2,050 份。回放逐 Tick 核对水量，排水中途保存重开后终态一致。 [验收数据](artifacts/runs/finite-water-threshold-final-2026-12-10/verified.json) · [薄水静止](artifacts/runs/finite-water-threshold-final-2026-12-10/sheet-closed.png) · [开口排空](artifacts/runs/finite-water-threshold-final-2026-12-10/sheet-drained.png) · [两池对照](artifacts/runs/finite-water-threshold-final-2026-12-10/settled.png)

### 有限双流体联测

每格容量 128 份。试验先查实际接触的岩浆是否满 64 份，再查同一接触水格是否满 16 份。侧向接触或水从上方到达时，在岩浆格结成圆石，水格扣 16 份。岩浆落到水中时，在水格结成圆石，原水格的份数全部列入冷却耗水。全额转化的岩浆和耗水分别对账。岩浆每 6 Tick 尝试移动一次，侧向一轮总量最多 32 份。两种流体共用预留、容量和提交规则。

复跑使用新目录。客户端打开 `mixed-checkpoint.sqlite3` 可继续观察，调试入口 `control lava-pour X Y Z UNITS` 一次注入 1–128 份，`control status` 分别显示两套账本。

```powershell
cargo run --release --locked -p engine-store --example finite_water_lab -- artifacts/runs/finite-lava-local
cargo test --release --locked --workspace
```

同一场景覆盖薄水补足、薄岩浆补足、双路汇水、跨分段下落、重力与侧向抢格、同一水格供给两边、墙隔开和岩浆排出。150 Tick 后全场恰有 7 个预定的圆石格，岩浆下落成岩发生在第 103 Tick。正序和逆序注入得到相同结果，SQLite 保存重开后逐 Tick 一致。另测了岩浆挡住排水路径时的薄水保留、同 Tick 补水和耗水时的湿度通知、成岩替换水格后的耕地退湿。 [回放结果](artifacts/runs/finite-lava/recheck/mixed-verified.json) · [DX12 下落中](artifacts/runs/finite-lava/mixed-before.png) · [DX12 稳定后](artifacts/runs/finite-lava/mixed-settled.png) · [259 项 Release 测试](artifacts/runs/finite-lava/workspace-tests.log)

### 有限双流体中档压测

离屏 A/B 共用水槽、出水口及成岩脚本。两组初始活跃流域相同，大组另有 29,480 个静止液体格，起始共 29,992 个液体格。预热 300 Tick，采样 400 Tick。第 380 Tick 停止部分供水并开闸，其他水槽和 16 个成岩点继续工作。两组的改格与成岩计数逐 Tick 一致，终态活跃格逐格一致，排水用时 191 Tick，全程各生成 944 块圆石。两个账本和 SQLite 重开均通过。

| 操作 | 小组 Tick P99 | 大组 Tick P99 |
|---|---:|---:|
| 停供前 | 0.47 ms | 12.42 ms |
| 停供及开闸后 | 0.88 ms | 13.94 ms |

大组停供后，流动阶段 P99 为 9.52 ms，接触检查为 3.92 ms，排水路径为 0.66 ms。活跃水槽的流路由玻璃隔开，出水路径重建随该水槽边界受限。增加静止存量使每 Tick 的存量遍历次数中位数从 960 增到 89,400，下一轮优先按变格、邻格和到期格唤醒。

同档大组在 DX12 下加入各 1,000 个漏斗、熔炉和初始掉落物，按 256 方块视野、512 方块渲染准备半径及 4 GiB 进程上限复测。采样平均 160.5 FPS，但全程帧间 P99 为 14.65 ms，快转 P99 为 14.56 ms，均超过 120 FPS 对应的 8.33 ms 帧预算。模拟维持 19.99 TPS，Tick P99 为 14.47 ms，无积压，进程峰值提交 682 MiB。单帧网格上传峰值 0.59 ms。客户端终态账本与离屏大组一致。 [离屏统计](artifacts/runs/finite-fluid-pressure-v1/headless/summary.json) · [DX12 统计](artifacts/runs/finite-fluid-pressure-v1/dx12/summary.json)

合入主线人物与 Steve 预设后，联合版的材质数组从所需 289 层改排为 145 层。上传与着色器共用每层的图块数，并在编译时检查设备基线。DX12 核对了 Steve 正面、背包蒙皮切换和物品图标。全工作区 264 项 Release 测试通过。同口径复跑平均 160.1 FPS，快转 P99 为 14.45 ms，Tick P99 为 15.05 ms，模拟 19.99 TPS，峰值提交 681 MiB，终态账本一致。 [Steve 实拍](artifacts/runs/skin-fluid-atlas-recheck/steve.png) · [背包实拍](artifacts/runs/skin-fluid-atlas-recheck/icons/inventory-steve.png) · [联合复跑](artifacts/runs/skin-fluid-atlas-recheck/pressure/dx12/summary.json)

```powershell
cargo build --release --locked -p engine-store --example baseline
cargo build --release --locked -p engine-client --bin engine-client
python -X utf8 -u tools/pressure/finite.py artifacts/runs/finite-fluid-pressure-local
```

## 方块与流体分层

常规水和岩浆在驻留分段里使用独立液体层，每个液体槽占一字节，干分段无需该层。水源、流动等级及水下植物仍能通过兼容查询投影成现有素材和交互所需的状态。地形查询只返回方块，`World::water_presence` 则统一读取常规水和有限水，并保留未加载区域的未知结果。

SQLite 版本 2 将液体种类及坐标写在地形索引之外，版本 1 的旧液体状态在读取后转换，保存时升级。精细有限水的存档版本 3 记录内部精度、待确认坐标和到期 Tick，读取原有每格 8 单位的有限水存档时按比例转换水量和账本。有限岩浆实验场使用版本 4，额外保存岩浆存量、回收、冷却和耗水账本。

### 流体与耕地联测

普通耕地通过 `World::water_presence` 检查同层两轴各 4 格。水稻用同一查询检查同层四个共边格。有限水结算后，耕地收到实际水格出现或消失的通知。湿润只读水的存在，进水与出水的水量账本由流体系统结算。

回归覆盖跨分段回湿、斜角四格、第五格、不同高度、停止供水、开闸排空和 SQLite 重开。排空时灌溉状态按农业的原有节奏下降，补水当步恢复湿度 7。水稻在同层有水时可播种，高一格的水触发播种拒绝。种子 `1122` 的新主世界另跑通了装杯、饮水和栽培。 [联合回放](artifacts/runs/ecology-fluid-joined/verified.json) · [稻田水槽复拍](artifacts/runs/fluid-agriculture-review/irrigation.png)

## 本轮诊断样本

本轮六阶段基线的工作区 76 项测试、格式和严格 Clippy 均通过。窗口回归使用独立存档完成，并用同一存档在 DX12 与 Vulkan 呈现、缩放和重开。

| 场景 | 实测 |
|---|---|
| DX12 实验场远程部署试验熔炉 | Tick 12 生效，1 个驻留分段、16,384 字节稠密体素载荷；暂停时积压 0 Tick。编辑到相应网格提交呈现的单次样本为 21.291 ms。 |
| DX12 流式世界在线切换生成规则 | Tick 17 查询时有 50 个驻留分段、819,200 字节稠密体素载荷，待推进 1 Tick。 |
| SQLite 增量保存 | 无编辑时仅更新世界元数据 1 行。编辑一个分段时更新 1 行世界元数据和 1 行分段。故障注入后可重开旧修订并重试。 |

体素载荷仅含稠密状态数组。呈现样本记到 CPU 提交呈现的时点。这些结果对应本机测试场景，可用 `control status` 重采，回退与旧存档兼容由自动测试核对。 [SQLite 写入用例](engine/store/src/tests.rs)

## 实时调试实验场

[Windows x64 便携实验包](dist/NativeSandbox-RuntimeLab-win-x64.zip) 解压后用 `Start.cmd` 启动。也可在开发目录运行 `cargo run --locked -p engine-client -- --runtime-lab`。默认使用独立的 `worlds/runtime-lab.sqlite3`，用 `--world worlds/review.sqlite3` 开一份新的对照。

1. 两台原生熔炉从相同的矿石和燃料开始加工。点击捕获鼠标，准星对准其中一台按 **F7**。HUD 显示操作 Tick、当前批次进度和下一批时长。当前批次使用已锁定的时长，新批次使用 200 Tick 原版策略或 100 Tick 实验策略。
2. **F8** 装入试验熔炉模块，对准空地按 **F10** 放置蓝色机器。对准机器，按 **1 → E** 放入矿石，按 **2 → E** 放入煤，按 **R** 取产物。
3. 加工中按 **F9**，试验机器会进入休眠，暂停加工、燃料消耗和输入输出。已有位置、碰撞、库存和批次留在世界里，HUD 仍可查看。按 **F8** 激活，也可先按 F5 保存，重开后再装入。
4. 在窗口运行时修改 [模块样例](fixtures/runtime-lab/smelter.json) 的 `cycle_ticks` 和 `revision`，保存后按 F8。装载只接受 `state_schema` 为 1、正修订号和 1–1200 Tick 的加工时长。参数无效时保留上一有效定义。源码启动也支持 `--module <文件>` 指定另一份配置。

试验模块是一份数据定义，由宿主同步执行。模块定义和机器批次分别保存，卸载请求在下一模拟步移除活动定义，该步即停止加工。实例恢复时，已有批次按原时长走完。方块外观由宿主保留。外部执行代码、跨模块依赖和任务或渲染资源回收留待后续原型。

工作区 20 个测试项、格式与 Clippy 均通过。[集成用例](engine/store/tests/survival_route.rs)核对了两台原生炉在第 200 Tick 均出 1 件、第 300 Tick 为 2 对 1。试验炉在第二批加工中卸载，等待、SQLite 重开、拒绝不兼容定义和装回后结果一致。便携包从含中文及空格的路径通过 DX12 窗口呈现和缩放，Vulkan 重新读写同一实验存档。另用旧 P2 存档的副本完成窗口打开与保存。

复现打包使用 `pwsh -File .\tools\package-p2.ps1 -RuntimeLab`。

### 林业与农作台科研

新建世界使用林业生成版本 17。橡树、结果橡树、白桦、云杉、杨树和金合欢各有一类树苗，木材按五个材料来源分类。持小石刀采掘自然树冠收取带芽叶枝。将叶枝、任意木棍和植物纤维各一份放入随身合成格，3 秒后取得对应树苗。原地整树采伐也能回收一份叶枝，邻冠可靠自然树干维持。苹果树是结果橡树，夏秋从叶下单独摘取熟果，砍下的原木归橡木。三种新原木可手工去皮、加工木材、投各类原有木炉或用木料机加工。

持纸笔对准流水、熟麦、木段、树苗或相关工位，可记录观察。双格农作台打开研究列表，随身带着纸笔及所列材料才能启动。研究随世界时间进展，完成后用高级工作台制造对应机器。用研究解锁的根灌口可向同层附近最多四株生长中的苗供水，树皮覆盖配合实供水缩短成长时间。断流后按可用水况继续生长。

可分别回放林业与科研，从自然叶枝跨两轮补种、伐木，再核对真实流水记录、扣料及 SQLite 续研。燃料、出材与实拍见[本轮联测记录](../mc_native_plan_v0.2/gameplay/t1_changes.md#林业科研与规则联测)。

~~~powershell
cargo test --locked --release -p engine-store --test survival_route -- forestry:: research_route:: --nocapture
~~~

### T1 农耕任务书与生存回放

进食按谷薯、蔬果、豆类与坚果、畜产与水产四类记录。连续吃同类，从第四份起饱和度补充减半，饱食、水分和四项营养照常。换一类从第一份重新计，跨类餐解除偏食。饮水、空容器和未成功的进食不计。面包、麦饼与纯麦粥归同类，豆麦粥和鱼蔬汤按跨类餐结算。

厨台两种家常饭每份提供 10 饱食、10 饱和与 2 水分。蛋白质、脂肪、维生素、微量元素分别按每格一份食材相加，各项最多 20。不同营养的饭菜分堆存放，食物鲜度沿用现有批次。用 `cargo test --locked --release -p engine-store --test survival_route -- nutrition:: t1_kitchen_keeps` 回放进食、厨台工单和存档重开。

在同一世界完成石器时代三项交接后按 **L**，选「T1 农耕」。开章显示高级工作台、石镰、晾晒架、石灶和堆肥。高级工作台和农业研究分别向外展开。农作台实际放好、成套纸笔已经制得后可查看「农业研究」，点一次「了解研究」显示十个课题方向。制造、实际研究和结业只检查各自的玩法条件。拖动空白处移动，滚轮缩放，右下可看「全图」或回到入口。悬停可看直接相连的任务。点详情中的物品，按 **R** 查获取或按 **U** 查用途，**Esc** 回原卡和原位置。左栏显示五项工业化准备。粮柜与大罐合计存 64 份净粮、收获本茬实际接受阀控供水的作物、从水力石磨领粗麦粉、从大陶窑领砖或带盖大罐、从大炭坑领木炭。五项可按任意顺序达成，完成后自动显示 T2。

任务界面读取已有的成熟采收和播种记录。小麦、石锄和铁矿石按当前世界生效的规则开放图鉴。储粮柜的获取显示实际工作台配方，需七块木材和一根草绳。用途列出柜子真正接受的种子和作物产物，准星指向已放置的储粮柜时也可用 R 或 U 查阅。成功存入农产后点亮「把收成存进仓」。运行 `cargo test --locked -p engine-client handbook::farming` 可复核任务书查询，运行 `cargo test --locked -p engine-store t1_cabinet_recipe_stores_farm_produce_and_records_only_a_real_deposit` 可回放制作和入仓。

普通工作台用木材 5、普通烧成砖 2、草绳 1 制高级工作台。高级台继承普通台配方，并负责专属台面工单。图鉴填格、手摆和领成品使用同一配方与工位规则，科研继续单独判断。木水轮的安装说明标出九格轮面和轴心。木闸石坝可直供第一畦，高岸木渠引水和轮斗提水可独立向水箱补水。

石镰、普通水袋、集肥托盘、石灶、晾晒架等可用普通工作台。普通水袋和圈肥在石器章分别接皮革和食水槽。已有石凿可在普通台给去皮木开槽。

结业回放可运行 `cargo test --release --locked -p engine-store --test survival_route farming_handoff_requires_five_live_milestones_instead_of_original_three -- --nocapture`。试验场预置围栏、轮轴、水利线路和两座大炉的部分结构，并补给原料。同档实际驯养、建及定型小窑、取陶、送粮入仓、磨粉、开阀供水后收成、烧砖和烧炭。供水后收成前及 T2 开章后均经 SQLite 重开校验。

图鉴的整机和逐层视图用于逐块搭建的小陶窑、大陶窑、烘干炉、砖烤炉、砖砌大炭坑和手搭木坝。农作台、厨台、木水轮、水力木料机、肥液木缸、高作业棚和预制木坝按整件放置显示占地和操作。折叠棚、草床和木架钩也能查到占地要求。

水力木料机的原木工单合在一张图鉴卡，按木材、木棍和木渠分行。带皮原木的行显示树皮副产。打开木料机可按所查产物和原料填入一段原木，再按正常流程下单。实际领取本机成品后点亮对应木作卡，也可登记首次水力成品。

棉铃分出棉籽和棉絮后，用手纺锭纺线，两股线在木织机合成一块棉布。小刀剪出的滤布可装进空闲木榨，蹲下空手右键取回。木榨每批使用一段甘蔗和一个空木杯，装布后会在领蔗汁时一并交付蔗渣。蔗段与蔗渣都能抄纸。将蔗汁倒入空陶锅会马上返还木杯，点火后有效加热 36 秒，再冷却 8 秒即可空手取粗糖，粗糖可用于糖渍草莓。火灭会暂停收浓，已经开始的冷却仍会继续。图鉴读取实际配方，任务卡由领取和装配记录点亮。可用 `cargo test --locked -p engine-store textile_and_sugar_orders_use_real_crops_tools_fire_and_saved_work` 回放采集、工单重开、停火恢复、冷却取糖和蔗渣抄纸。

水轮和木管的用途页可反查水力搅拌。搅拌条目从工单读取用水、母液产量和额定工时。「母液首次入缸」任务卡可查原肥获取与用途，第一批母液进入肥液木缸时点亮。

木车由高级工作台制作轮毂、车轮、车架后组装。对准平整地面摆放，停稳后右键打开 18 格货箱。可点「一键装车」，把主背包及已装备背包里的散货移入车厢，超出的留在原包，快捷栏和工具照常手动取放。按 Shift 加右键牵引或停车，空车可按 Shift 加左键收起。带盖大陶罐用四份筛净黏土和一份细砂塑形，避雨阴干 4 分钟，再用大陶窑烧成。放好后右键开盖，在 27 格内存干谷、豆、种子和粗粉。可运行 engine-store 的 `cart_crafts_tows_and_preserves_cargo_across_a_save` 与 `grain_jar_dries_fires_and_keeps_only_dry_goods` 回放制作、装运、烧制与回读。

木风箱由高级工作台制成。把风嘴贴在大陶窑窑芯侧翼的外墙，底部垫实，后端用一格同轴短轴接转动的水轮。短窑仍可烧八坯。长窑自然通风可烧十二坯，足量供风可开放全部十六个装位。超过自然通风装量的批次需要更高的有效温档，断轴后余热先渐退，跌出温档则暂停。窑口可查当前可用装量，领取实际超量成品后点亮风箱选做任务。

砖烤炉可独立建在灶旁。用七块普通砖和两块耐热砖围绕炉门搭两层炉壳，底部六格须有支撑。留空炉门前方、炉膛和后上烟道。厨台用细麦粉和一杯水揉一份面团，完工后空杯回到原格。持面团、柴或炭、引火料分别对炉口右键，再用引火具点火。温度到 180°C 后累计烘烤 45 秒，点火、升温和低温时段另算。烤好后空手右键取面包。

草莓点心是选做。厨台用一份小麦面团、一份草莓、一份粗糖与一杯花生油或炼好的动物油备坯，油杯在原格返还。砖炉达到 195°C 后累计烤 55 秒。烤好的点心沿用生坯的相对鲜度，配方输入和工时都可从图鉴查询。

田间暖炉芯与田面齐平。十字每臂从内向外铺高温砖、铺地砖、铺地砖，相邻两条完整臂暖一块 3×3 田。装炭点火后只抵消冬季生长减速。中段可换含管砖，也可在独立田边铺含管砖。高级工作台以 1 块铺地砖和 1 根普通木水管制作含管砖，侧口随摆放方向朝前，底部接阀控木管。稻田可以贴实水或用含管砖侧灌。侧灌供水时，侧口覆盖的耕地只能播种水稻，停供后空田可以改种。每口每秒最多实际送 9 份，湿度到 0 暂停，恢复后续长。满湿时约 300 秒成熟。

普通田同层邻水由近及远逐步达到湿度 4、2、1、1，持续喷灌可到 6–7。成熟时确定本茬产量。普通小麦基础收成 2–3 粮，丰产品系与施肥各最多增加 1 粮。持石镰对准作物右键，收同层 3×3 内同种成熟株，收成直接入包。默认留茬，蹲下右键切换到小麦打捆。手打和机打都得带糠麦粮、原品系麦种和长秆。带糠麦粮经装网手筛或水力风选获得等量净麦及秕壳。单株整收及留茬所得麦粒可直接制粉。

把四份长秆、麸皮等合适的余料堆成一份原肥，水力搅拌机用十份清水拌成十份母液。阀门控制 0%、5%、10%、20% 四档，每格每茬只对实际收到的前 20 份混合液兑肥。缺肥时补清水，换档保留已用额度。准星可查该株母液和混合液用量。四株麦整收的长秆能给九株作物各供一茬 5% 薄肥，余一份母液。

畜牧可用托盘集肥，成年羊剪毛后可纺线织衣。鞣制槽用水与树皮制鞣液，干皮浸鞣后晾整，可做八杯耐用水袋。任务卡按真实操作点亮，背包和工位的图鉴共用执行配方。

在开发目录复跑两种地形交接、混种供肥、九株麦四种收法、畜产、风箱和点心的存读档对照。

    cargo test --locked --release -p engine-store --test survival_route -- handoff:: mixed_farm:: wheat_harvest:: livestock_goods:: wheel_assistance brick_molds_air_dry brick_oven_bakes --nocapture --test-threads=1

## P2 原版基础玩法世界原型

从统一菜单选择 `survival-p2`，或在 PowerShell 的开发目录运行 `cargo run --locked -p engine-client -- --world worlds/survival-p2.sqlite3`。新建此场景使用种子 `1122` 的 64×64 方块原型世界。点击窗口捕获鼠标。另开一份试玩存档时，可用 `cargo run --locked -p engine-client -- --world worlds/review.sqlite3 --seed 1122`。已有存档按自身内容打开，`--seed` 用于指定新世界种子。

| 操作 | 按键 |
|---|---|
| 移动、跳跃、视角 | WASD、Space、鼠标，Esc 释放鼠标 |
| 挖掘、放置 | 按住鼠标左键挖掘，右键放置。挖掘后走近掉落物拾取 |
| 背包与快捷栏 | E 打开背包，滚轮或 1–9 选择固定快捷栏 |
| 配方与制作 | Tab 打开物品栏和图鉴，F4 查手持物用途。格位配方在物品栏或工作台制作，普通生存专用的直接配方从图鉴提交。 |
| 熔炉输入与出料 | 准星对准熔炉，`E` 放入选中槽的矿石或燃料，`R` 取出产物 |
| 种植与食用 | 选锄用 `H` 耕地，选种子用 `G` 播种，选面包用 `Z` 食用 |
| 丢弃与存档 | `Q` 丢弃选中槽的一件物品。打开背包后，将鼠标指向物品栏或面板内的快捷栏格位，再按 `Q` 丢弃该格的一件物品。`F5` 保存，关闭窗口也会保存 |

### 试玩路径

1. 出生时背包为空。HUD 上可看坐标。种子 1122 的出生点附近，`x=-6, z=1` 有树，`x=-3, z=2` 和 `x=-6, z=-5` 有外露石头。先采两个原木，制作木材和木棍，再徒手取得首批石头。
2. 制作石镐和熔炉。`x=4, z=2` 可采煤，`x=3, z=-2` 用石镐采铁矿。把熔炉放下，分别选铁矿与煤按 `E`，待产物栏出现铁锭后按 `R`。也可在加工中按 `F5` 并重开，检查库存、燃料与进度。
3. 出生点周围的野草可获得种子。用石头与木棍做锄，选中它对草地或泥土按 `H`，再选种子对耕地按 `G`。湿地小麦约 32 秒成熟，干地约 53 秒，收获三份小麦可制作面包。

### 当前对照口径

| 领域 | 这版可核对的行为及简化 |
|---|---|
| 世界与挖放 | 固定范围的种子地形，出生点附近安排可重复寻找的原料。持鼠标挖掘时按状态和工具计时，石头、煤和熔炉检查镐，铁矿检查石镐。掉落物采用简化下落、近身拾取和到期清理。放置成功后扣除一份库存。 |
| 库存与配方 | 36 个可选堆栈槽，常见物品上限 64。用列表预览配方并确认，确认时一起结算材料和输出。容量不足时留存原料或剩余掉落物。 |
| 熔炉与种植 | 铁矿熔炼 200 Tick，煤 1,600 Tick、木材 300 Tick 的基础数值取自原版源码。熔炉持久化输入、燃料、输出及进度，堵塞时保留未完成进度。种植使用确定的简化生长周期，食物表先用于行走消耗及进食恢复。 [原版熔炉计时与燃料](../references/minecraft-1.12.2/sources/server/net/minecraft/tileentity/TileEntityFurnace.java#L198) |

已用从空背包开始的[集成用例](engine/store/tests/survival_route.rs)，跑通采集、合成两级镐、放置熔炉、熔炼中途 SQLite 重开、一次性取铁锭以及作物成熟收获。同一 seed 可复现，另一 seed 会改变地形。DX12 与 Vulkan 均完成新场景呈现、缩放及存档重开。行为差异与下一步取舍由后续试玩确认。SQLite 保持原表结构，P2 生存状态作为可选存档数据保存，原有 P1 存档可继续载入。

## P1 可玩原型 · 2026-12-08

在开发目录运行 `cargo run --locked -p engine-client -- --courtyard`，打开自制的 Mineral Courtyard 双区块场景。首次点击捕获鼠标，Esc 释放。

| 操作 | 按键 |
|---|---|
| 移动、跳跃、转视角 | WASD、Space、鼠标 |
| 挖掉或放置对准的方块 | 左键或右键，1–4 选择材料 |
| 切换世界的中继器行为 | F |
| 查询或发送中继器脉冲 | E 或 R，准星对准金色中继器 |
| 刷新渲染配色 | F6 |
| 保存 | F5 或关闭窗口。标题显示提交修订号或失败原因 |

默认使用 `worlds/courtyard.sqlite3`。`--world <文件>`可创建或打开另一份存档。`artifacts/runs/` 可放独立测试存档。

- 实际窗口在本机 RTX 5060 Laptop 的 DX12 和 Vulkan 均完成网格呈现与缩放，物理表面从 1855×1190 调整到 1391×892。Vulkan 重新打开了 DX12 保存的同一存档，并写入修订 2。可用 `--world <测试文件> --smoke` 做快速验证。`WGPU_BACKEND=dx12` 或 `vulkan` 可单独验证后端。
- SQLite 使用自有 schema 1、WAL 和单写入事务。P1 提交整份小世界快照，保存命名方块 ID、玩家位置/朝向、Tick、开关和中继器计数。用真实项目存档通过提交前后终止进程、插入失败回滚并重试、旧会话写入拒绝和重开测试。
- 中继器关闭时保留原方块、占位与基础挖放。自动计数、专项交互及脉冲停用，保存重进后仍保持。拆除中继器后恢复该功能，原对象不会重建。区块编辑及配色变化使已排队的旧网格结果失效。
- 从未修改的 [1.12.2 服务端 JAR](../references/minecraft-1.12.2/server.jar) 运行三项几何样本，核对负坐标取整、包围盒障碍接触位置及射线命中南面。相同输入已加入 [Rust 功能测试](engine/core/tests/courtyard.rs)。对照覆盖基础几何，完整原版玩家运动、联网和世界生成另有专项。
- 工作区 15 个测试项（含进程中断测试的子进程入口）、格式、Clippy 均通过。性能验证按用户安排后续分批做，场景与采集口径见 [性能清单](../mc_native_plan_v0.2/delivery/13_benchmarks.md#p1-后续性能验证)。

## P0 / WP02 首轮结果 · 2026-12-08

5 项项目测试通过，覆盖负坐标和极值坐标、跨区块变更、无效命令整步拒绝、调色板转直接索引、重复回放和网格面。两种存储在每个回放逻辑步的全部 8,192 个体素一致。单方块得到 6 个外露面，跨区块相接方块得到 10 个，同材质相邻方块在同分段内合为 6 个四边形。网格还逐项核对了覆盖位置、方向和材质。BTreeMap 按分段坐标组织数据，逻辑步固定为 50 ms 的游戏时间，可以用无界面工具连续推进。

Release 微基准用 Windows 11 build 26200、Core Ultra 7 255H、Rust 1.96.1。在两个分段中分别以 1、17、257 种非空气状态起始，按固定种子 1122 运行 16,384 条写命令。每种条件做单条和 32 条两种每步批量，各 3 轮，调换后端先后。每组写入负载完成后核对两后端的全部状态。每组另计 100 次分段的输入采样、可见面和贪心合并时间。下表编辑耗时为 3 轮中位数，包含命令验证和脏分段计算。

| 初始状态种数 | 密集数组 B/分段 | Rustcraft B/分段 | 32 条/步的密集数组 ns/条 | 32 条/步的 Rustcraft ns/条 |
|---|---:|---:|---:|---:|
| 1 | 16,392 | 2,144 | 23.9 | 31.4 |
| 17 | 16,392 | 2,896 | 22.8 | 47.2 |
| 257 | 16,392 | 16,472 | 23.4 | 31.9 |

空间指标包括分段对象和所属状态缓冲，不含分配器或世界索引开销。这是所测两种实现的 CPU 微基准，Rustcraft 逐格通过其 `set_blocks` 接入。第一阶段保留密集数组作核心基线，Rustcraft 暂留实验对照。低种类内容的内存收益值得在真实地图上再测。按 [实施计划](../mc_native_plan_v0.2/delivery/implementation_plan_v0.2.1.md) 的顺序，P1 验证窗口、保存重进和本体功能开关。
