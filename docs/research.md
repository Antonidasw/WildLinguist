# WildLinguist 调研报告：魔兽世界：无限（美服）中文玩家翻译助手

> 调研日期：2026-12-08。
> **目标版本：魔兽世界：无限（WoW: Forever，客户端 1.60.x，美服）。** 正式服和怀旧服暂不考虑。
> 标注「待验证」的结论只有第三方或间接来源，要在 Phase 0 实测确认。

---

## 0. 结论

1. **魔兽插件（Lua）不能联网，所以没法直接调 AI。** 能做到的形态是「游戏内插件 + 电脑上的伴侣程序」：AI 调用和 API key 都只放在伴侣程序里。这样正好满足「每个人自己配 key、开源仓库里不放 key」的要求。
2. **无限用的是正式服（Mainline）的界面架构，Midnight 的插件限制也一起继承了。** 在副本里，聊天内容对插件是加密的，插件既读不到也发不出。可是**地下城和团本恰恰是最需要沟通的地方**，所以副本内的聊天只能从游戏外部拿：聊天日志文件，或者截图识字（OCR）。这是 Phase 0 第一个要验证的问题。
3. **官方简体中文名是现成的。** 无限的国服和国际服同时上线，所以无限自己的新内容也有官方简中。物品名不需要 AI。而且**已经有插件 WoWeuCN Plus** 在无限里给鼠标提示加了中文名和中文任务文本，我们不用重复造轮子，应该专注它没做的部分：**聊天**。
4. **AI 用在两个地方：**
   - 来话翻译。无限的国际服聊天里混着多种语言，已有的词典类插件只能翻已知词条，大模型能翻任意语言的整句。
   - 回复助手：输入中文，变成地道的英文游戏用语。
   - 用 Haiku 5.5 时，每小时成本是**几美分**的量级。
5. **兼容所有 AI：** 实现两种协议就能覆盖几乎全部服务商：「OpenAI 兼容接口」和「Anthropic 原生接口」。

---

## 1. 需求拆解

| 痛点 | 具体场景 | 解决方式 | 需要 AI？ |
|---|---|---|---|
| 英文专有名词看不懂 | 物品、法术、NPC、地名、副本 | **鼠标提示交给 WoWeuCN Plus**（已支持无限）。我们补上它没做的：聊天里的物品/法术链接后面附中文名 | **否** |
| 别人说的话看不懂 | 缩写（LFM、WTS、BiS、UBRS、ress、oom、inc）、口语、整句，还有法语、西语等其他语言 | ① 离线黑话词典：鼠标悬停解释<br>② AI 整句翻译，结合术语表和上下文，任何语言都能翻成中文 | 词典否 / 整句是 |
| 不知道怎么回复 | 想表达一句中文，不知道怎么说 | ① 离线快捷短语（分类菜单，点一下插入）<br>② AI：输入中文，给出 1～3 种英文说法（含游戏缩写版），复制到剪贴板 | 短语否 / 自由句是 |
| 单词不会拼 | 想说「逐风者」「黑上」但不知道英文 | 离线反查：`/wl 黑石塔上层` 显示 Upper Blackrock Spire (UBRS)。物品和法术可以直接把链接插进输入框，不用手拼 | **否** |

不需要 AI 的部分只要做成插件就能独立发布，没有伴侣程序也能用。

---

## 2. 硬约束

### 2.1 魔兽插件沙盒

- 插件运行在受限的 Lua 环境里：**没有 HTTP、没有 socket、不能读写任意文件**。
- 插件唯一能写到磁盘的是 SavedVariables，而且只在 `/reload` 或下线时写入，**不能用来实时通信**。
- 推论：**API key 绝不能进插件**。插件发不出请求；而且 SavedVariables 是明文，用户求助时常会把 WTF 目录整个发出去。

### 2.2 无限客户端的特点（第三方来源，待验证）

- 客户端版本 **1.60.1.71139**（11 月 29 日数据），界面版本号 **16001**。
- **和正式服共用界面架构，Midnight 的插件限制全部生效：**
  - **在副本里，聊天消息以加密值（Secret Value）的形式交给插件，插件不能用插件通信或普通聊天向其他玩家发消息。**
  - 战斗日志事件对插件不可用。
  - 加密值可以**显示**（交给界面渲染），但不能读取、比较或拼接。
- API 差异：
  - `GetItemInfo` 和 `GetSpellInfo` 已移除，改用 `C_Item` 和 `C_Spell` 命名空间。
  - `WOW_PROJECT_ID` 返回的是正式服的值，判断「是不是无限」要看 `GetBuildInfo()` 的版本号（1.60.x）。
- 1.60.1：试玩账号不能发插件消息；插件在副本外用 `SendChatMessage` 发 EMOTE 需要硬件事件（也就是玩家点击或按键）。
- **影响：** 开放世界升级时，插件能正常处理聊天。到了地下城和团本，插件就「瞎了」，只能显示原文。

### 2.3 暴雪条款的红线

| 做法 | 风险 | 先例 |
|---|---|---|
| 读取游戏进程内存 | **高，不做** | BabelChat 的伴侣程序用 ReadProcessMemory，社区有违反 EULA 的警告 |
| 替用户发按键或自动发言 | **高，不做** | 自动化输入是外挂和脚本的典型特征 |
| 读取游戏自己写的文件（聊天日志、SavedVariables） | 低 | WarcraftLogs 上传器、WeakAuras Companion |
| 截屏读取插件画在屏幕上的像素 | 低～中（灰色，但很普遍） | Parley、Lyre |
| 截屏识别聊天框文字（OCR） | 低～中 | 和直播、录屏软件一样只是「看屏幕」，但用在副本内等于绕过了插件限制，见 §8 |
| 置顶的透明覆盖窗口 | 低 | Discord、OBS 覆盖层 |
| 剪贴板（用户自己按 Ctrl+V） | 低 | 普通的复制粘贴 |

设计原则：**伴侣程序只「看」不「动」**。不碰游戏进程，不发按键，用户自己按发送。

---

## 3. 无限上已有的同类插件

| 项目 | 做什么 | 和我们的关系 |
|---|---|---|
| **WoWeuCN Plus** | 无限的简中任务文本，以及物品、法术、NPC 中文名的鼠标提示。有中英双语模式。数据绑定客户端版本，版本不匹配时自动关闭，避免显示错的翻译 | **鼠标提示和任务直接用它，不重复做**。我们的插件要和它共存，不重复往提示里加中文 |
| **AzerLingo** | 鼠标指向时按 Ctrl+C，弹出英文名和 Wowhead 链接 | 「查英文名」的思路一样；我们做的是中文反查英文，加插入链接 |
| **Forever Translate** | 西、葡、俄、德、法常见词后面附灰色英文提示；整句翻译要装开源的 Windows 桌面程序 | 不覆盖中文；它的「插件 + 开源桌面程序」结构可以参考 |
| **Dragoman** | 国际服聊天里，每条外语消息下面加一行译文，纯离线 | 只翻已知词条和固定句式，不能翻任意整句 |
| **One World Translator** | 离线翻译，目标语言支持简中 | 同上，只翻已知词条 |
| **LamboGuide** | 无限的 AI 攻略问答，要装配套的辅助程序 | 证明「插件 + 辅助程序 + AI」在无限上可行，但它不做聊天翻译 |
| Parley（经典怀旧服） | 伴侣程序**读屏幕像素**（插件把聊天画成色块） | 像素数据桥的技术参考 |
| Azeroth Companion | 伴侣程序接任意 OpenAI 兼容接口，数据走 SavedVariables | 「任意 OpenAI 兼容接口」的参考；reload 通道不适合聊天 |

**市场空白：** 无限上还没有「**AI 整句翻译成中文 + 中文到英文的回复助手 + 自带 key 且服务商不限**」的方案。已有的都是词典式插件，或者只面向西欧语言。

---

## 4. 推荐架构

```
┌──────────────────────── 游戏内（Lua 插件 WildLinguist）────────────────────────┐
│ A1 聊天链接附中文：[Thunderfury, …] → 后面附（雷霆之怒，逐风者的祝福之剑）     │
│ A2 反查与插入：/wl 黑上 → Upper Blackrock Spire (UBRS)；物品/法术可插入链接   │
│ A3 黑话词典：悬停解释 LFM / UBRS / ress / WB…（离线）                           │
│ A4 快捷短语：分类菜单（组队/副本/交易/社交），点一下插入英文                    │
│ A5 数据桥（可选）：把副本外的聊天编码成屏幕角落的色块                            │
│ （鼠标提示和任务中文 → 交给 WoWeuCN Plus）                                      │
└───────────────────────────────┬─────────────────────────────────────────────────┘
          副本外：屏幕像素（单向、只读） │ 副本内：WoWChatLog.txt 或聊天框 OCR
┌───────────────────────────────▼──── 伴侣程序（桌面，开源）──────────────────────┐
│ B1 来源：像素解码 ／ 聊天日志 ／ OCR → (频道, 发言人, 原文)                    │
│ B2 本地预处理：去重缓存、匹配官方名和黑话（完整中英对照表放在这里，SQLite）    │
│ B3 LLM 适配层：OpenAI 兼容 ｜ Anthropic 原生   ← 用户自己的 key（系统钥匙串）  │
│ B4 输出：透明置顶覆盖层（译文 + 原文对照）                                      │
│ B5 回复助手：全局热键 → 输入中文 → 英文候选 + 回译 → 复制到剪贴板             │
└─────────────────────────────────────────────────────────────────────────────────┘
                                │ 用户自己按 Enter → Ctrl+V → Enter
                                ▼
                            游戏聊天框
```

### 4.1 官方中英对照数据

- **来源：无限客户端自己的 DB2 表**，enUS 和 zhCN 各一份，用 CASC 工具从客户端解析。因为国服同步上线，**无限新增的内容也有官方简中**。
  - wago.tools 是否支持无限这个产品，待验证。
  - NPC 名和任务文本是否在客户端数据里也待验证。WoWeuCN Plus 提到「客户端自带部分中文任务文本」。
- **分两处存放：**
  - **伴侣程序**里放完整的中英对照表（SQLite），用来给 AI 注入术语，没有体积压力。
  - **插件**里只放 A1 和 A2 需要的部分：物品、法术、副本名，按需加载。无限只有 60 级以前的内容，物品量比正式服小得多，体积可控。
- 仓库里放数据生成脚本（`tools/build-data`），每个补丁后重跑一遍，跟着客户端版本号走。WoWeuCN Plus 也是这么做的。
- 为什么一定要双语，而不是把客户端整个改成中文：**队友说的都是英文名**，你需要两套名字同时出现，才能跟人沟通。

### 4.2 游戏 → 伴侣的数据通道（副本内外分开处理）

| 通道 | 副本外 | 副本内 | 实时性 | 结构化 | 难度 | 风险 | 建议 |
|---|---|---|---|---|---|---|---|
| **像素数据桥**（插件画色块，伴侣截屏解码） | ✅ | ❌ 插件读到的是加密值 | 好（10～30 Hz） | 是 | 中 | 低～中 | 副本外的主方案 |
| **WoWChatLog.txt**（`/chatlog`） | ✅ | **可能可以**（客户端自己写文件，待验证） | **不确定**：旧帖说不是实时写入 | 半结构化 | 低 | 低 | **Phase 0 头号验证项**；如果实时又包含副本内聊天，可以全程只用它 |
| **聊天框 OCR**（本地 OCR，或交给带视觉的模型） | ✅ | ✅ | 好 | 否 | 中高：字体、颜色、聊天框定位 | 低～中 | 副本内的备选，由用户自己开启 |
| SavedVariables | — | — | 差（要 `/reload`） | 是 | 低 | 低 | 只用来同步设置和词典 |
| 读进程内存 | — | — | — | — | — | **高** | **不做** |

像素桥的实现要点：
- 插件在屏幕角落画色块，每块 2×2 或 4×4 像素，每个通道只用 4～8 级来抗失真。
- 数据帧结构：序号 + 长度 + 校验 + UTF-8 内容。
- 通道是单向的，插件循环播放最近的消息，伴侣按序号去重。
- 截屏在 Windows 上用 Windows Graphics Capture API。

OCR 的实现要点：
- 让用户给聊天框框选一个区域。建议单独开一个「翻译用」聊天标签，只显示队伍和团队频道，用清晰的字体和较大字号。
- 识别可以用 Windows 自带的 OCR（免费、本地），或者把截图发给支持视觉的模型（更准，但不是所有服务商都支持）。

### 4.3 伴侣 → 玩家

插件没有实时的「收」通道，所以：
- **看译文**：用透明、置顶、鼠标可穿透的覆盖窗口，贴在聊天框旁边。游戏要用「窗口化（全屏）」模式。
- **发英文**：伴侣把译文放进剪贴板，**用户自己**按 Enter 打开聊天框，Ctrl+V 粘贴，再按 Enter 发送。在副本里也能用，因为发言的是玩家本人，不是插件。
- **回复助手**是最简单的 AI 功能，**不需要任何数据通道**：按热键弹出输入框 → 输入中文 → 给出英文候选和回译 → 回车复制，焦点切回游戏。适合当第一个 AI 功能交付。

---

## 5. 多 AI 服务商兼容和 API key 管理

### 5.1 两种协议覆盖几乎所有服务商

| 协议 | 覆盖 |
|---|---|
| **OpenAI Chat Completions 兼容**（自定义 `base_url` + `model` + `key`） | OpenAI、DeepSeek、通义千问（DashScope 兼容模式）、Kimi（Moonshot）、智谱 GLM、Google Gemini（OpenAI 兼容端点）、OpenRouter、Groq、Mistral、xAI，以及本地的 Ollama、LM Studio |
| **Anthropic Messages 原生** | Claude（默认推荐 `claude-haiku-5-5`）。走原生接口能用上 prompt caching 等特性 |

- 设置界面：内置常用服务商的预设，再加一个「自定义 OpenAI 兼容」入口。
- 实现：自己写一个薄适配层，每种协议就是一个 POST。也可以用现成库：Python 有 LiteLLM，TypeScript 有 Vercel AI SDK。
- 「测试连接」按钮：发一句固定文本，显示延迟和返回结果。
- 本地模型（Ollama）：零成本，聊天内容不出本机。
- 如果副本内走 OCR 加视觉模型：需要服务商支持图片输入。不支持的话先用本地 OCR 转成文字。

### 5.2 key 的存放

- **存进操作系统钥匙串**：Windows 凭据管理器、macOS 钥匙串。配置文件里只放服务商、模型、base_url。
- 开发者可以用环境变量覆盖（例如 `WILDLINGUIST_API_KEY`）。
- 仓库层面：`.gitignore` 排除本地配置，开启 GitHub secret scanning 的 push protection；日志里绝不打印 key。
- key 只从用户电脑发到用户自己选的服务商，**伴侣程序不连任何我们自己的服务器**。

---

## 6. 翻译质量设计

1. **按需注入术语表**：先在本地匹配消息里出现的官方名和黑话，只把命中的那几条对照放进 prompt。
2. **中英双向的「60 级时代黑话对照表」**是本项目独有的核心资产（社区可以贡献，无限的新内容会带来新黑话）：

   | 国服说法 | 美服说法 |
   |---|---|
   | 黑上 / 黑下 | UBRS / LBRS |
   | 黑石深渊 / 黑石塔 | BRD / BRS |
   | 斯坦索姆 / 通灵学院 / 厄运之槌 | Strat / Scholo / DM |
   | 血色修道院（墓地 / 图书馆 / 武器库 / 大教堂） | SM (GY / Lib / Arm / Cath) |
   | 熔火之心 / 奥妮克希亚 | MC / Ony |
   | 求组 / 缺人 | LFG / LFM / LF1M |
   | 出售 / 收购 | WTS / WTB |
   | 坦 / 奶 / 输出 | tank / healer / dps |
   | 拉怪 / 灭了 | pull / wipe |
   | 召唤 / 拉人 | summon |
   | 复活 | rez / ress |
   | 需求 / 贪婪 | need / greed |
   | 世界 buff | world buffs / WBs |
   | 没蓝了 | oom |
   | 毕业装 | BiS |

3. **上下文**：把同一频道的最近几句一起发给模型。
4. **系统提示要点**：
   - 说明这是「魔兽世界：无限（60 级原版艾泽拉斯）」美服的聊天。
   - 物品名、玩家名、数字原样保留。
   - 任何语言都译成中文，用国服术语，简短。
   - 回复方向给「正常版」和「缩写版」两个候选，再附回译。
5. **少调 AI**：
   - 本地 LRU 缓存（交易频道刷屏的重复率很高）。
   - 已经是中文、纯表情、`ty` / `gg` 这类消息走本地词典。
   - 每 300～500 ms 攒一批一起翻。
6. 覆盖层里**永远显示原文和译文对照**。

---

## 7. 成本估算（Haiku 5.5）

定价（Anthropic 一方 API，≤100K token 的请求）：输入 $0.10 / 百万 token，输出 $0.50 / 百万 token。以官方定价页为准。

假设很活跃：每小时翻译 600 句，每句约 60 token 原文、40 token 译文，系统提示加术语约 2,000 token。

| 方式 | 输入 | 输出 | 每小时 |
|---|---|---|---|
| 一句一请求、不缓存 | 600 × 2,060 ≈ 124 万 token → $0.12 | 2.4 万 token → $0.012 | **≈ $0.14** |
| 10 句一批 | 60 × 2,000 + 3.6 万 ≈ 15.6 万 token → $0.016 | $0.012 | **≈ $0.03** |

每天玩 3 小时，一个月大约 **$3～13**。只翻队伍、团队、密语频道，不翻交易和综合频道，成本还能再降一个数量级。

如果副本内用截图加视觉模型：一张聊天框截图大约几百 token，只在聊天框有变化时才发。成本同样在每小时几美分到一毛的量级（待实测）。

---

## 8. 风险清单

| 风险 | 应对 |
|---|---|
| 暴雪条款 | 只看不动：不读内存、不发按键、不自动发言；README 写清楚原理；把像素桥、OCR、覆盖层都做成可选 |
| **副本内的聊天读取** | 暴雪让副本内聊天对插件加密，是为了防止插件自动处理战斗沟通。我们的伴侣程序只是给人看翻译，不做任何自动化，但用 OCR 读副本聊天仍然是在规则的灰色地带。**默认关闭，由用户自己决定是否开启，并给出风险说明** |
| 无限刚上线（2026-11-04），API 变动快 | 只用稳定 API；按客户端版本号做兼容检查；每个补丁跑回归 |
| 数据随补丁过期 | 数据生成脚本加 CI，按版本号发布 |
| 和 WoWeuCN Plus 冲突 | 检测到它已加载，就不往鼠标提示里加中文名，只做聊天相关功能 |
| 隐私 | 按频道开关（密语默认询问）；README 说明会把哪些文本发给你选的服务商；提供本地模型选项 |
| 机翻错误 | 原文对照；回复给回译；术语表兜底 |

---

## 9. 路线图

**Phase 0：在无限客户端上做技术验证（1～2 周）**
1. 实测哪些场景聊天会变成加密值：开放世界、地下城、团本、战场；副本内战斗和非战斗分开测。
2. 实测 `WoWChatLog.txt`：写入延迟多少；**副本内的队伍和团队聊天有没有写进去**。
3. 聊天框 OCR 原型：识别准确率、延迟、在不同 UI 缩放下的表现。
4. 像素桥原型：解码正确率和吞吐。
5. 数据管线原型：从无限客户端导出 enUS 和 zhCN 的物品、法术、副本表，查无限新内容的 zhCN 覆盖率。
6. 和 WoWeuCN Plus 一起装，确认没有冲突。

**Phase 1：纯插件版（不需要 AI，可以发 CurseForge / Wago）**
- A1 聊天链接附中文，A2 反查和插入链接，A3 60 级时代黑话词典，A4 快捷短语。
- 验收：在无限英文客户端里，`/wl 雷霆之怒` 能插入链接；聊天里的物品链接后面显示国服名；鼠标悬停 UBRS 能看到「黑石塔上层」。

**Phase 2：伴侣程序（自带 key）**
- 2a 回复助手：热键 → 中译英 → 剪贴板。不需要数据通道，最快能交付。
- 2b 副本外来话翻译：像素桥 → 覆盖层。
- 2c 副本内来话翻译：聊天日志或 OCR（按 Phase 0 的结果二选一）。
- 多服务商设置页、钥匙串存储、测试连接按钮。

**Phase 3：打磨**
- 社区维护的黑话词典、按频道的策略、本地模型一键配置。

---

## 10. 需要你拍板的决定

1. **伴侣程序技术栈**
   - **Tauri**（Rust + Web 界面）：安装包小，覆盖层和截屏都有成熟方案。**推荐。**
   - **C# / .NET**：只做 Windows 的话最省事，屏幕捕获、Windows 自带 OCR 和覆盖窗口都最顺手。
   - **Python**：原型最快，但打包分发和覆盖层体验差一些。
2. **首发平台**：只做 Windows 吗？
3. **副本内的聊天**：Phase 0 之后，如果聊天日志不能实时，要不要提供 OCR（默认关闭，用户自己开启）？
4. **鼠标提示**：直接让用户配合 WoWeuCN Plus 使用（推荐），还是我们自己也做一份？

---

## 参考来源

- 魔兽世界：无限：[World of Warcraft: Forever goes live globally November 4（暴雪）](https://worldofwarcraft.blizzard.com/en-us/news/24315820/world-of-warcraft-forever-goes-live-globally-november-4)；[Carve a New Path with World of Warcraft: Forever（暴雪）](https://worldofwarcraft.blizzard.com/news/24302093/)；[World of Warcraft: Forever（wiki）](https://warcraft.wiki.gg/wiki/WoW_Forever)；[《魔兽世界：无限》全球上线（凤凰网）](https://tech.ifeng.com/c/8xnYs1xxOBM)；[17173 专访：「无限」是魔兽的第三条路](https://news.17173.com/content/09132026/164426360.shtml)
- 无限的插件限制：[WoW Forever Addon Restrictions](https://wowforevertierlist.com/addons/restrictions)；[WoW Forever Addon Development Guide: Interface 16001](https://wowforeverguides.com/addons/developers)；[Patch 1.60.1 API changes](https://warcraft.wiki.gg/wiki/Patch_1.60.1/API_changes)；[Secret Values](https://warcraft.wiki.gg/wiki/Secret_Values)；[Midnight Alpha Addon API Changes（PDF）](https://upload3.inven.co.kr/upload/2025/10/04/bbs/MidnightPublicAlphaAddonAPIChanges.pdf)；[Combat Philosophy and Addon Disarmament in Midnight（暴雪）](https://news.blizzard.com/en-us/article/24246290/combat-philosophy-and-addon-disarmament-in-midnight)
- 无限上的同类插件：[WoWeuCN Plus](https://www.curseforge.com/wow/addons/woweucn-plus)；[AzerLingo](https://www.curseforge.com/wow/addons/azerlingo)；[Forever Translate](https://www.curseforge.com/wow/addons/forever-translate)；[Dragoman](https://www.curseforge.com/wow/addons/dragoman)；[One World Translator](https://www.curseforge.com/wow/addons/one-world-translator)；[LamboGuide](https://www.curseforge.com/wow/addons/lamboguide)
- 技术参考：[Parley](https://www.curseforge.com/wow/addons/parley)（[GitHub](https://github.com/Duhlude/parley/releases)）；[BabelChat](https://www.curseforge.com/wow/addons/babelchat)；[Azeroth Companion](https://awesome.ecosyste.ms/projects/github.com%2Fnardo86%2Fazeroth-companion)；[AzerothLM](https://github.com/chefm4tt/AzerothLM)
- 聊天日志：[MACRO chatlog](https://warcraft.wiki.gg/wiki/MACRO_chatlog)；[WoWInterface：/chatlog 非实时](https://wowinterface.com/forums/showpost.php?p=9736&postcount=7)
