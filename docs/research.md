# WildLinguist 调研报告：美服中文玩家的游戏内翻译助手

> 调研日期：2026-12-08（当前版本为 Midnight 12.x）。
> 标注「待验证」的结论只有间接来源，要在 Phase 0 里实测确认。

---

## 0. 结论

1. **魔兽插件（Lua）不能联网，所以没法直接调 AI。** 能做到的形态是「游戏内插件 + 电脑上的伴侣程序」：AI 调用和 API key 都只放在伴侣程序里。这样正好满足「每个人自己配 key、开源仓库里不放 key」的要求。
2. **最大的痛点「英文物品名看不懂」不需要 AI。** 暴雪客户端数据里本来就有官方简体中文名（zhCN）。把它导出成对照表放进插件，就能在鼠标提示和聊天链接上直接显示中文名。这部分离线、即时、免费、零误差，应该最先做。
3. **AI 用在两个地方：** 翻译别人说的话（含缩写和黑话），以及把你想说的中文变成地道的英文游戏用语。用 Haiku 5.5 时，每小时成本是**几美分**的量级。
4. **Midnight 的新限制：** 在 M+、首领战、PvP 对局里，插件读到的聊天内容是「加密值（Secret Value）」，插件既不能读也不能发聊天。同类项目（Parley）在这些场景直接暂停。我们也应该默认暂停，这些时候靠插件内的离线短语和术语。
5. **兼容所有 AI：** 实现两种协议就能覆盖几乎全部服务商：「OpenAI 兼容接口」和「Anthropic 原生接口」。

---

## 1. 需求拆解

| 痛点 | 具体场景 | 解决方式 | 需要 AI？ |
|---|---|---|---|
| 英文专有名词看不懂 | 物品、法术、副本、首领、地名、坐骑、成就 | 官方中英对照表：鼠标提示里显示中文名，聊天里的物品/法术链接后面附中文名 | **否** |
| 别人说的话看不懂 | 缩写（LFM、WTS、BiS、KSM、brez、lust、inc、oom）、口语、整句 | ① 离线黑话词典：鼠标悬停解释<br>② AI 整句翻译，结合术语表和上下文 | 词典否 / 整句是 |
| 不知道怎么回复 | 想表达一句中文，不知道怎么说 | ① 离线快捷短语（分类菜单，点一下插入）<br>② AI：输入中文，给出 1～3 种英文说法（含游戏缩写版），复制到剪贴板 | 短语否 / 自由句是 |
| 单词不会拼 | 想说「炉石」「嗜血」但不知道英文 | 离线反查：`/wl 嗜血` 显示 Bloodlust，或者直接把物品/法术链接插进输入框，不用手拼 | **否** |

不需要 AI 的部分只要做成插件就能独立发布，没有伴侣程序也能用。这样所有用户都能用上，门槛最低。

---

## 2. 硬约束

### 2.1 魔兽插件沙盒

- 插件运行在受限的 Lua 环境里：**没有 HTTP、没有 socket、不能读写任意文件**。
- 插件唯一能写到磁盘的是 SavedVariables，而且只在 `/reload` 或下线时写入。读取也只在加载时发生一次，所以**不能用来实时通信**。
- 推论：API key 放进插件也没用，插件根本发不出请求。另外 SavedVariables 是明文，用户求助时常会把 WTF 目录整个发出去，所以 **key 绝不能进插件**。

### 2.2 Midnight（12.x）的插件限制

- 暴雪「插件缴械（Addon Disarmament）」：alpha 说明写的是「在副本内，聊天消息以 Secret Value 形式交给 Lua，插件不能向其他玩家发送任何通信（插件通信和普通聊天都不行）」。
- 后来放宽了：报道称限制**只在首领战和 M+ 进行中生效**。12.0.7 起，货币、拾取、金钱、声望、经验这类聊天事件不再加密。
- Parley 的页面给了实际行为：零售服在 **M+ 钥石进行中、PvP 对局、首领战** 期间会隐藏聊天，Parley 在这些场景暂停。
- Secret Value 可以**显示**（交给 FontString 渲染），但不能读取、比较或拼接。所以在受限场景里，插件既没法自己处理聊天，也没法把聊天转交给伴侣程序。
- 「受限场景具体包括哪些」**待验证**：要在开放世界、普通副本、副本内非战斗、首领战、M+、战场、竞技场分别实测。

### 2.3 暴雪条款的红线

| 做法 | 风险 | 先例 |
|---|---|---|
| 读取游戏进程内存 | **高，不做** | BabelChat 的伴侣程序用 ReadProcessMemory，社区有违反 EULA 的警告 |
| 替用户发按键或自动发言 | **高，不做** | 自动化输入是外挂和脚本的典型特征 |
| 读取游戏自己写的文件（聊天日志、SavedVariables） | 低 | WarcraftLogs 上传器、WeakAuras Companion、Raider.IO 客户端 |
| 截屏读取插件画在屏幕上的像素 | 低～中（灰色，但很普遍） | Parley、Lyre |
| 置顶的透明覆盖窗口 | 低 | Discord、OBS 覆盖层 |
| 剪贴板（用户自己按 Ctrl+V） | 低 | 普通的复制粘贴 |

设计原则：**伴侣程序只「看」不「动」**。不碰游戏进程，不发按键，用户自己按发送。

---

## 3. 已有同类项目

| 项目 | 形态 | 游戏 → 伴侣 | 伴侣 → 玩家 | 借鉴点 |
|---|---|---|---|---|
| **BabelChat** | 插件 + Windows 伴侣（DeepL） | 读进程内存，250ms 一次 | 覆盖层 | 插件内置几百条游戏术语，离线可用；**内存读取不要学** |
| **Parley** | 插件 + Windows 伴侣（仅限经典怀旧服） | **读屏幕像素**（插件把数据画成色块） | 覆盖层 | 不碰进程；受限场景自动暂停 |
| **Lyre** | 插件 + 伴侣 | 屏幕上的像素条 | — | 像素通道的又一个先例 |
| **Forever Translate** | 插件 + 开源桌面程序 | 未知 | 未知 | 插件内的离线黑话提示，用 `/ftr gloss` 开关 |
| **Azeroth Companion** | 插件 + 伴侣，**接 OpenAI 兼容接口** | SavedVariables（需要 `/reload`） | 「Inbox」写回 | 已证明「任意 OpenAI 兼容接口」这条路可行；但 reload 通道不适合聊天 |
| **AzerothLM** | 中继，用 LiteLLM 接多家服务商 | — | — | 用 LiteLLM 做多服务商适配 |
| **Dual Locale Tooltip / TrTool** | 纯插件 | — | — | 本地化客户端里在提示中显示英文名，**方向和我们相反，但技术完全一样** |
| **WoWeuCN Plus** | 纯插件 | — | — | 给欧服/美服玩家提供中文任务和提示，但只支持 WoW: Forever，不支持正式服 |
| SlangSight / WTFMeansThat | 纯插件 | — | — | 黑话词典 |

**市场空白：** 目前**没有**「正式服、英文客户端里显示简体中文官方名 + 中英双向 AI 聊天助手 + 自带 key 且服务商不限」的开源项目。已有的翻译插件大多面向英语玩家看外语，或者只支持经典怀旧服或 WoW: Forever。

---

## 4. 推荐架构

```
┌──────────────────────── 游戏内（Lua 插件 WildLinguist）────────────────────────┐
│ A1 双语鼠标提示：物品/法术/坐骑/成就/地名 → 附官方简中名                        │
│ A2 聊天链接附中文：[Hearthstone] → [Hearthstone](炉石)                          │
│ A3 反查与插入：/wl 嗜血 → Bloodlust，可一键把链接插进输入框                     │
│ A4 黑话词典：悬停解释 LFM / KSM / brez…（离线）                                 │
│ A5 快捷短语：分类菜单（组队/副本/交易/社交），点一下插入英文                    │
│ A6 数据桥（可选）：把非受限场景的聊天编码成屏幕角落的色块                        │
└───────────────────────────────┬─────────────────────────────────────────────────┘
                                │ 屏幕像素（单向、只读）／或 WoWChatLog.txt
┌───────────────────────────────▼──── 伴侣程序（桌面，开源）──────────────────────┐
│ B1 来源：像素解码 → (频道, 发言人, 原文, 物品ID…)                               │
│ B2 本地预处理：去重缓存、黑话/官方名匹配、已是中文的跳过                        │
│ B3 LLM 适配层：OpenAI 兼容 ｜ Anthropic 原生   ← 用户自己的 key（系统钥匙串）  │
│ B4 输出：透明置顶覆盖层（译文 + 原文对照）                                      │
│ B5 回复助手：全局热键 → 输入中文 → 英文候选 + 回译 → 复制到剪贴板             │
└─────────────────────────────────────────────────────────────────────────────────┘
                                │ 用户自己按 Enter → Ctrl+V → Enter
                                ▼
                            游戏聊天框
```

### 4.1 插件端：官方中文名数据从哪来

英文客户端里只有 enUS 文本，运行时拿不到中文名，所以**中文名必须作为数据随插件发布**。

| 来源 | 覆盖 | 优点 | 缺点 |
|---|---|---|---|
| **客户端 DB2 表**（经 wago.tools 导出 CSV，或者用 CASC 工具从本地客户端解析） | 物品（ItemSparse）、法术（SpellName）、坐骑、成就、货币、地图/区域、地下城手册里的副本和首领 | 官方数据，可以脚本化，每个补丁重跑一遍就行 | 每个版本要更新；**NPC 名和任务文本大多不在客户端里**（待验证） |
| **暴雪 Game Data API** | 物品、法术等。不传 locale 参数时返回的多语言名里含 `zh_CN`（例：埃提耶什 / 阿泰絲） | 官方 API | 需要申请 client id；逐条请求慢，有限流 |
| Wowhead 之类的网站 | 全 | 全 | **不要抓取**（站点条款） |

做法：仓库里放一个**数据生成脚本**（`tools/build-data`），输入 enUS 和 zhCN 两份 DB2 CSV，输出 Lua 表。CI 在每个补丁后重跑，生成的数据随插件发布。

- 体积估算：物品约 15 万～20 万条，每条约 30 字节，原始 Lua 约 5 MB；法术过滤掉内部法术后约 5 万条。做法是按类别拆成按需加载的模块（LoadOnDemand），用紧凑编码，只收录玩家看得到的条目。
- 为什么坚持 **zhCN 而不是 zhTW**：台服和国服的译名差别很大（例：Atiesh = 埃提耶什 / 阿泰絲；Kel'Thuzad = 克尔苏加德 / 科爾蘇加德）。你十几年的记忆是国服译名。
- 「把美服客户端直接改成中文」不是好方案：论坛反映美服对简体中文支持不完整，有登录问题，繁体是台服译名。更重要的是，**队友说的都是英文名**，你需要中英两套名字同时出现，才能跟人沟通。

### 4.2 游戏 → 伴侣的数据通道对比

| 通道 | 实时性 | 结构化 | 受限场景 | 实现难度 | 风险 | 建议 |
|---|---|---|---|---|---|---|
| **像素数据桥**（插件画色块，伴侣截屏解码） | 好（10～30 Hz） | 是（频道、发言人、物品 ID） | 读不到（插件拿到的是加密值） | 中：颜色保真、UI 缩放、HDR 都要处理 | 低～中 | **主方案** |
| **WoWChatLog.txt**（`/chatlog`） | **不确定**：旧帖说不是实时写入 | 半结构化 | 可能能读到（客户端写的，待验证） | 低 | 低 | Phase 0 实测，实时的话做备选 |
| **OCR 截图**（本地 OCR，或交给带视觉的模型） | 好 | 否 | 能读到 | 中高：字体、颜色、聊天框定位 | 低 | 备选；受限场景是否启用交给用户决定 |
| SavedVariables | 差（要 `/reload`） | 是 | — | 低 | 低 | 只用来同步设置和词典，不传聊天 |
| 读进程内存 | 好 | 是 | — | — | **高** | **不做** |

像素桥的实现要点：
- 插件在屏幕角落画 N×M 个色块，每块 2×2 或 4×4 像素，每个通道只用 4～8 级灰阶来抗失真。
- 数据帧结构：序号 + 长度 + 校验 + UTF-8 内容。
- 通道是单向的，伴侣没法回 ACK，所以插件循环播放最近的消息，伴侣按序号去重。
- 截屏在 Windows 上用 Windows Graphics Capture API，macOS 上用 ScreenCaptureKit（需要用户授权屏幕录制）。

### 4.3 伴侣 → 玩家

插件没有实时的「收」通道，所以：
- **看译文**：用透明、置顶、鼠标可穿透的覆盖窗口，贴在聊天框旁边。游戏要用「窗口化（全屏）」模式。不想要覆盖层的话，也可以放在第二块屏幕上。
- **发英文**：伴侣把译文放进剪贴板，**用户自己**按 Enter 打开聊天框，Ctrl+V 粘贴，再按 Enter 发送。这一步刻意不自动化。
- **回复助手**是最简单的 AI 功能，**不需要任何数据通道**：按全局热键弹出输入框 → 输入中文 → 给出英文候选和回译 → 回车复制，焦点切回游戏。适合当第一个 AI 功能交付。

---

## 5. 多 AI 服务商兼容和 API key 管理

### 5.1 两种协议覆盖几乎所有服务商

| 协议 | 覆盖 |
|---|---|
| **OpenAI Chat Completions 兼容**（自定义 `base_url` + `model` + `key`） | OpenAI、DeepSeek、通义千问（DashScope 兼容模式）、Kimi（Moonshot）、智谱 GLM、Google Gemini（OpenAI 兼容端点）、OpenRouter、Groq、Mistral、xAI，以及本地的 Ollama、LM Studio |
| **Anthropic Messages 原生** | Claude（默认推荐 `claude-haiku-5-5`）。走原生接口能用上 prompt caching 等特性 |

- 设置界面：内置常用服务商的预设（名称、base_url、推荐模型），再加一个「自定义 OpenAI 兼容」入口，用户填任意地址都行。
- 实现：自己写一个薄适配层（每种协议就是一个 POST，流式可选）。也可以用现成库：Python 有 LiteLLM，TypeScript 有 Vercel AI SDK。翻译场景用不到工具调用，薄适配层足够，依赖也少。
- 「测试连接」按钮：发一句固定文本，显示延迟和返回结果。
- 本地模型（Ollama）：零成本，聊天内容不出本机，适合在意隐私的用户。

### 5.2 key 的存放

- **存进操作系统钥匙串**：Windows 凭据管理器、macOS 钥匙串，Linux 用 Secret Service。配置文件里只放服务商、模型、base_url。
- 开发者可以用环境变量覆盖（例如 `WILDLINGUIST_API_KEY`），方便调试。
- 仓库层面：`.gitignore` 排除本地配置，开启 GitHub secret scanning 的 push protection；日志里绝不打印 key。
- key 只从用户电脑发到用户自己选的服务商，**伴侣程序不连任何我们自己的服务器**。开源代码可以查证这一点。

---

## 6. 翻译质量设计

通用大模型翻游戏聊天，常见问题是**专有名词翻错**（把 lust 翻成「欲望」），以及**黑话不懂**。对策：

1. **按需注入术语表**：先在本地匹配消息里出现的官方名和黑话，只把命中的那几条对照放进 prompt。prompt 很短，和服务商无关，结果也稳定。
2. **中英双向的「游戏黑话对照表」**是本项目独有的核心资产（社区可以贡献）：

   | 国服说法 | 美服说法 |
   |---|---|
   | 大米 / 钥石 | M+ / key / keystone |
   | 开荒 | prog |
   | 灭了 / 团灭 | wipe |
   | 坦 / T / 奶 / 输出 | tank / healer / dps |
   | 拉怪 / 开怪 | pull |
   | 打断 / 驱散 | kick / interrupt / dispel |
   | 嗜血 / 英勇 | lust / BL / hero |
   | 战复 | brez / BR / combat res |
   | 拉人 / 门 | summon / portal |
   | 吃药 / 合剂 | pot / flask |
   | 毕业装 | BiS |

3. **上下文**：把同一频道的最近几句一起发给模型，帮它判断缩写指什么。
4. **系统提示要点**：说明这是美服魔兽聊天；物品名、玩家名、数字原样保留；中文输出用国服术语；简短。回复方向给「正常版」和「缩写版」两个候选，再附回译，让你确认意思没跑偏。
5. **少调 AI**：本地 LRU 缓存（交易频道刷屏的重复率很高）；已经是中文、纯表情、纯数字、`ty` / `gg` 这类消息走本地词典；每 300～500 ms 攒一批一起翻。
6. 覆盖层里**永远显示原文和译文对照**，翻错了也能看出来。

---

## 7. 成本估算（Haiku 5.5）

定价（Anthropic 一方 API，≤100K token 的请求）：输入 $0.10 / 百万 token，输出 $0.50 / 百万 token。以官方定价页为准。

假设很活跃：每小时翻译 600 句，每句约 60 token 原文、40 token 译文，系统提示加术语约 2,000 token。

| 方式 | 输入 | 输出 | 每小时 |
|---|---|---|---|
| 一句一请求、不缓存 | 600 × 2,060 ≈ 124 万 token → $0.12 | 2.4 万 token → $0.012 | **≈ $0.14** |
| 10 句一批 | 60 × 2,000 + 3.6 万 ≈ 15.6 万 token → $0.016 | $0.012 | **≈ $0.03** |

每天玩 3 小时，一个月大约 **$3～13**。只翻组队、团队、密语频道，不翻交易和综合频道，成本还能再降一个数量级。延迟方面，Haiku 级别的模型一般在 1 秒左右返回，聊天场景可以接受。

---

## 8. 风险清单

| 风险 | 应对 |
|---|---|
| 暴雪条款 | 只看不动：不读内存、不发按键、不自动发言；README 写清楚原理；把像素桥和覆盖层做成可选 |
| Midnight API 频繁变动 | 插件只用稳定 API（鼠标提示后处理、聊天过滤）；每个补丁跑回归；具体 API 名以 12.x 文档为准 |
| 受限场景读不到聊天 | 默认暂停并提示；用户可以开启 OCR 备选（有风险说明）；离线短语和词典照常可用 |
| 数据随补丁过期 | 数据生成脚本加 CI，补丁日自动出新版本 |
| 隐私 | 按频道开关（密语默认询问）；README 说明会把哪些文本发给你选的服务商；提供本地模型选项 |
| 机翻错误 | 原文对照；回复给回译；术语表兜底 |

---

## 9. 路线图

**Phase 0：技术验证（1～2 周）**
1. 实测 Midnight 当前版本：哪些场景聊天会变成加密值，插件在哪些场景能读、能发。
2. 实测 `WoWChatLog.txt` 的写入延迟，以及受限场景的聊天是否也写进日志。
3. 像素桥原型：不同分辨率、UI 缩放、HDR 下的解码正确率和吞吐。
4. 数据管线原型：导出 ItemSparse 和 SpellName 的 enUS/zhCN 版本，生成 Lua 表，测内存占用和新资料片内容的 zhCN 覆盖率。

**Phase 1：纯插件版（不需要 AI，可以发 CurseForge / Wago）**
- A1 双语鼠标提示，A2 聊天链接附中文，A3 反查和插入链接，A4 黑话词典，A5 快捷短语。
- 验收：英文客户端里，鼠标指向任意当前资料片物品都能看到国服名；`/wl 炉石` 能插入链接。

**Phase 2：伴侣程序（自带 key）**
- 2a 回复助手：热键 → 中译英 → 剪贴板。不需要数据通道，最快能交付。
- 2b 来话翻译：像素桥（或聊天日志）→ 覆盖层。
- 多服务商设置页、钥匙串存储、测试连接按钮。

**Phase 3：打磨**
- 社区维护的黑话词典、按频道的策略、本地模型一键配置、macOS 支持、任务文本按需翻译（任务文本不在客户端数据里，只能用 AI 翻）。

---

## 10. 需要你拍板的决定

1. **伴侣程序技术栈**
   - **Tauri**（Rust + Web 界面）：安装包小，Windows 和 macOS 都能做，覆盖层和截屏都有成熟方案。**推荐。**
   - **C# / .NET**：只做 Windows 的话最省事，屏幕捕获和覆盖窗口最顺手。
   - **Python**：原型最快，但打包分发和覆盖层体验差一些。
2. **首发平台**：只做 Windows 吗？大部分玩家在 Windows 上。
3. **受限场景（M+ / 首领战 / PvP）的策略**：默认暂停（跟暴雪的意图一致），要不要提供 OCR 选项？
4. **数据范围**：只收录当前资料片（体积小），还是收录全部历史物品？

---

## 参考来源

- Midnight 插件限制：[Combat Philosophy and Addon Disarmament in Midnight（暴雪）](https://news.blizzard.com/en-us/article/24246290/combat-philosophy-and-addon-disarmament-in-midnight)；[Midnight Alpha Addon API Changes（PDF）](https://upload3.inven.co.kr/upload/2025/10/04/bbs/MidnightPublicAlphaAddonAPIChanges.pdf)；[Combat Addon Restrictions Eased in Midnight（Icy Veins）](https://www.icy-veins.com/wow/news/combat-addon-restrictions-eased-in-midnight/)；[Patch 12.0.7 API changes](https://warcraft.wiki.gg/wiki/Patch_12.0.7/API_changes)；[Secret Values](https://warcraft.wiki.gg/wiki/Secret_Values)；[PCGamesN 报道](https://www.pcgamesn.com/world-of-warcraft/midnight-alpha-disables-combat-mods)
- 同类项目：[BabelChat](https://www.curseforge.com/wow/addons/babelchat)；[Parley](https://www.curseforge.com/wow/addons/parley)（[GitHub](https://github.com/Duhlude/parley/releases)）；[Forever Translate](https://www.curseforge.com/wow/addons/forever-translate)；[Azeroth Companion](https://awesome.ecosyste.ms/projects/github.com%2Fnardo86%2Fazeroth-companion)；[AzerothLM](https://github.com/chefm4tt/AzerothLM)；[WoWGPT](https://www.curseforge.com/wow/addons/wowgpt)；[Dual Locale Tooltip](https://www.curseforge.com/wow/addons/dual-locale-tooltip)；[TrTool](https://www.curseforge.com/wow/addons/trtool)；[WoWeuCN Plus](https://www.curseforge.com/wow/addons/woweucn-plus)；[SlangSight](https://www.curseforge.com/wow/addons/slangsight)
- 聊天日志：[MACRO chatlog](https://warcraft.wiki.gg/wiki/MACRO_chatlog)；[WoWInterface：/chatlog 非实时](https://wowinterface.com/forums/showpost.php?p=9736&postcount=7)
- 数据来源：[暴雪 API 多语言名示例（zh_CN）](https://docs.rs/crate/bubblehearth/latest/source/src/localization.rs)；[Item Search API 返回全部语言](https://us.forums.blizzard.com/en/blizzard/t/item-search-api-not-using-locale/37255)；[wow.tools / wago.tools](https://warcraft.wiki.gg/wiki/Wow.tools)
- 美服客户端语言：[Changing Your Text Language（暴雪客服）](https://us.support.blizzard.com/en/article/11417)；[美服选简体中文的登录问题](https://us.forums.blizzard.com/en/wow/t/265438/1)
