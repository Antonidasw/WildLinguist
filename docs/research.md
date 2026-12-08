# WildLinguist 调研报告：魔兽世界：无限（美服）中文玩家翻译助手

> 调研日期：2026-12-08。
> **目标版本：魔兽世界：无限（WoW: Forever，客户端 1.60.x，美服）。** 正式服和怀旧服暂不考虑。
> 标注「待验证」的结论只有第三方或间接来源，要在 Phase 0 实测确认。

## 决策记录

| 日期 | 决策 |
|---|---|
| 2026-12-08 | 只做魔兽世界：无限 |
| 2026-12-08 | **副本内的聊天翻译必须支持，同时要尽一切可能避免封号风险** |
| 2026-12-08 | **光靠鼠标提示不够**，常用界面要不用悬停就能看到名字 |
| 2026-12-08 | 成本不敏感（作者每月有 API 额度），默认用 Claude Haiku 5.5，质量优先；但仍兼容所有服务商，供开源用户自带 key |
| 2026-12-08 | 伴侣程序**优先兼容 macOS**，常驻内存目标 **200 MB 以内** |
| 2026-12-08 | **选定路线 A**：游戏客户端用简体中文（整个游戏都是官方简中），插件反过来补英文名，并把发出去的链接转成英文。退路是路线 B，见 §4.0 |
| 2026-12-08 | **已确认**：作者现在就在美服无限用简体中文客户端，登录和游戏都正常 |

---

## 0. 结论

1. **魔兽插件（Lua）不能联网，所以没法直接调 AI。** 能做到的形态是「游戏内插件 + 电脑上的伴侣程序」：AI 调用和 API key 都只放在伴侣程序里。
2. **来话翻译统一用「屏幕识字（OCR）」。** 伴侣程序像录屏软件一样截取聊天框区域，在本机识别文字后交给 AI 翻译。
   - 它**不碰游戏进程、不读游戏文件、不往游戏里发任何东西**，用的是 OBS、Discord 屏幕共享、系统截图同一套系统接口。
   - 副本内外都能用，不受插件加密限制的影响。
   - 原来设想的另外两条路都放弃：「插件画色块」在副本内无效，而且属于插件刻意向外输出数据；「读聊天日志」在无限上可能要等退出游戏才写入，而且暴雪曾专门修改战斗日志的写入时机来对付游戏外的实时工具。
3. **选定路线 A：客户端用简体中文，插件补英文。** 物品属性、装备效果、任务、天赋、界面全是官方简中，读得最快。名字需要英文是为了跟人沟通，所以插件做这几件事：
   - 在掷骰、拾取、目标框体等界面，中文名旁边直接显示英文名，不用悬停；
   - 把你发出去的物品链接转成英文；
   - 别人发来的英文链接后面附中文（副本外）。
   - 这些都靠官方中英对照数据（国服同步上线），不需要 AI。
   - 退路是路线 B：英文客户端 + 整张提示中文化，只在简中客户端不能用时才做。
4. **回复助手零风险：** 输入中文 → 得到英文候选 → 复制到剪贴板 → 自己粘贴发送。副本里同样能用。
5. **伴侣程序用 Tauri 2（Rust）**：macOS 和 Windows 一套代码。在 Mac 上用系统自带的屏幕捕获（ScreenCaptureKit）和文字识别（Vision），**200 MB 以内是合理且可达的目标**。
6. **兼容所有 AI：** 实现「OpenAI 兼容接口」和「Anthropic 原生接口」两种协议即可。默认 Claude Haiku 5.5。

---

## 1. 需求拆解

| 痛点 | 具体场景 | 解决方式 | 需要 AI？ |
|---|---|---|---|
| 英文专有名词和装备属性看不懂，而且不想一个个悬停 | 物品提示里的属性和效果（+15 Stamina、Equip: …、Chance on hit: …、套装效果），以及拾取、掷骰（有时间限制）、商人、任务奖励、拍卖行、专业配方、目标框体、地名、聊天里的物品链接 | **路线 A**：客户端切简体中文，提示和界面本来就是官方中文（§4.0）；插件在中文名旁补英文名，**不用悬停**（§4.1） | **否** |
| 别人说的话看不懂（**副本内外都要**） | 缩写（LFM、WTS、UBRS、ress、oom、inc）、口语、整句，还有法语、西语等其他语言 | 屏幕识字 + AI 整句翻译 + 术语表；离线黑话词典兜底 | 是（词典部分否） |
| 不知道怎么回复 | 想表达一句中文，不知道怎么说 | ① 离线快捷短语（插件内菜单）<br>② AI 回复助手：中文 → 英文候选 + 回译 → 剪贴板 | 短语否 / 自由句是 |
| 单词不会拼 | 想说「逐风者」「黑上」但不知道英文 | 离线反查：`/wl 黑石塔上层` 显示 Upper Blackrock Spire (UBRS)；物品和法术直接 Shift+点击插入链接，插件自动转成英文 | **否** |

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
- **影响：** 副本里，插件没法给聊天里的物品链接加中文（消息是加密的），也没法替你发言。副本内的翻译只能在游戏外完成，这正是屏幕识字要解决的问题。

### 2.3 风险分级和取舍

没有任何第三方工具能拿到暴雪「保证不封号」的书面承诺。这里按**和游戏的接触程度**来分级，我们只做最低的两级。

| 级别 | 做法 | 本项目 | 理由 |
|---|---|---|---|
| 0 | 游戏内插件，只用公开 API，不做自动化 | ✅ 采用 | 插件本身就是暴雪提供的机制 |
| 0 | 剪贴板（用户自己按 Ctrl+V / ⌘V 发送） | ✅ 采用 | 普通的复制粘贴 |
| 1 | **截取屏幕画面并识字**（系统录屏接口） | ✅ 采用 | 和 OBS、Discord 共享屏幕、系统截图是同一件事；不接触游戏进程和文件；看到的是你本来就能看到的文字，没有额外信息 |
| 1 | 置顶的覆盖窗口 | ✅ 采用 | 系统级的普通浮动窗口 |
| 2 | 读取游戏写的日志文件 | ⚠️ 只做可选实验 | 本身很常见（Warcraft Logs），但暴雪在 10.2 专门把战斗日志改成战斗结束才写入，用来对付游戏外的实时覆盖层。在副本战斗中实时读日志，正好撞在这条线上 |
| 2 | 插件把数据画成色块，交给外部程序读取 | ❌ 放弃 | 副本内无效；本质是插件刻意向外输出数据，和像素外挂的手法相同，容易被误判 |
| 3 | 读游戏内存、注入、替用户按键或自动发言 | ❌ 绝不做 | 反作弊重点检测的对象 |

关于第 1 级「在副本里用识字翻译聊天」：暴雪对游戏外覆盖层下手的原因，是它们提供了**战斗信息上的优势**（10.2 的战斗日志事件）。我们只是把你屏幕上已有的聊天换一种语言显示，不提供任何新信息，也不做任何自动化。这是目前能做到的、风险最低的副本内方案。

---

## 3. 无限上已有的同类插件

| 项目 | 做什么 | 和我们的关系 |
|---|---|---|
| **WoWeuCN Plus** | 无限的简中任务文本，以及物品、法术、NPC 中文名的鼠标提示；有中英双语模式；数据绑定客户端版本 | 路线 A（中文客户端）用不到它。路线 B 时任务文本交给它；提示由我们整张中文化，检测到它已加载时避免重复 |
| **AzerLingo** | 鼠标指向时按 Ctrl+C，弹出英文名和 Wowhead 链接 | 「查英文名」的思路一样；我们做的是中文反查英文，加插入链接 |
| **Forever Translate** | 西、葡、俄、德、法常见词后面附英文提示；整句翻译要装开源的 Windows 桌面程序 | 不覆盖中文 |
| **Dragoman** / **One World Translator** | 离线词典式翻译 | 只翻已知词条，不能翻任意整句 |
| **LamboGuide** | 无限的 AI 攻略问答（配套辅助程序） | 不做聊天翻译 |
| **Warchest Companion** | 每隔几秒读 `WoWChatLog.txt`，转发无限的交易频道 | 说明无限上至少部分聊天会写进日志。但 ForeverGuild 插件提醒「无限可能要等退出游戏才写入」，所以要实测 |

**市场空白：** 无限上还没有「**副本内外都能用的 AI 整句翻译成中文 + 中文到英文的回复助手 + 免悬停双语名称 + 自带 key 且服务商不限**」的方案。

---

## 4. 推荐架构

```
┌──────────────────────── 游戏内（Lua 插件 WildLinguist，零外部通信）──────────────┐
│ （前提：客户端文本语言 = 简体中文，界面和提示本来就是官方中文）                   │
│ A1 免悬停英文名：提示首行、掷骰/拾取/商人/任务奖励/拍卖行/专业/目标框体/地名      │
│     例：雷霆之怒，逐风者的祝福之剑 / Thunderfury, Blessed Blade of the Windseeker │
│ A2 发出的链接转英文：Shift+点击插入的中文链接 → 英文链接，队友看到的是英文       │
│ A3 收到的英文链接附中文（副本外）：[Thunderfury, …] → 附（雷霆之怒…）            │
│ A4 反查：/wl 黑上 → Upper Blackrock Spire (UBRS)；/wl Thunderfury → 雷霆之怒   │
│ A5 黑话词典：悬停解释 LFM / UBRS / ress / WB…（离线）                             │
│ A6 快捷短语：分类菜单（组队/副本/交易/社交），点一下插入英文                      │
└──────────────────────────────────────────────────────────────────────────────────┘
          ▲ 用户自己按 Enter → ⌘V → Enter                   │ 屏幕画面（系统录屏接口，只读）
          │                                                 ▼
┌─────────┴──────────────────────────── 伴侣程序（Tauri 2，开源）──────────────────┐
│ B1 截取聊天框区域（ScreenCaptureKit / Windows.Graphics.Capture），画面变了才处理 │
│ B2 本机识字（Apple Vision / Windows.Media.Ocr）→ 拆行 → 按时间戳去重             │
│ B3 本地预处理：匹配官方名和黑话（完整中英对照表，SQLite）、缓存、跳过中文         │
│ B4 LLM 适配层：OpenAI 兼容 ｜ Anthropic 原生   ← 用户自己的 key（系统钥匙串）    │
│ B5 输出：透明置顶覆盖层（译文 + 原文对照）                                        │
│ B6 回复助手：全局热键 → 输入中文 → 英文候选 + 回译 → 复制到剪贴板               │
└──────────────────────────────────────────────────────────────────────────────────┘
```

插件和伴侣程序**之间没有任何通信**，两边各自独立工作。只装插件也有完整的离线功能。

### 4.0 物品提示怎么读得快：两条路线

**问题：** WoWeuCN Plus 是把中文**附在英文下面**，提示变成两倍长；基础属性行（+15 Stamina、Two-Hand、Requires Level 60）也未必翻译。对母语是中文的人来说，最快的读法是：**属性和效果只看中文，只有名字中英双语**，名字留英文是为了跟队友沟通。

#### 路线 A：客户端切成简体中文，插件反过来补英文（✅ 已选定，已确认可用）

- 多篇中文教程说，美服（正式服）可以在战网里把「文本语言」改成简体中文，会额外下载 1 GB 多的语言包。但**无限的美服是否允许、能不能正常登录，没有找到确认**。过去有人在美服怀旧服选简中后，登录时报「服务器语言与客户端不一致」。**你在战网设置里试一下就知道（几分钟）。**
- 能用的话：
  - **整个游戏都是官方简中**：物品属性、装备效果、套装、任务、天赋、法术书、界面。读得最快，零翻译误差，零维护，这是暴雪自带的设置，没有风险。
  - **插件的工作反过来做**：
    - 提示第一行补英文名，拾取、掷骰等界面显示「雷霆之怒 / Thunderfury」；
    - `/wl` 查英文名；
    - **把你发出去的物品链接转成英文**：物品链接显示的是发送者客户端的语言，不转的话队友会看到中文，已有插件 NativeLinks 做的就是这件事；
    - 副本外，别人发的英文链接后面附中文。
  - 聊天翻译和回复助手不变（伴侣程序截屏识字）。
- 待验证：
  - 副本内（插件限制下），发出去的链接还能不能转成英文。转不了的话，可以在伴侣程序的回复助手里自动带英文名。
  - 中文客户端里的聊天框，截屏识字的效果。

#### 路线 B：保持英文客户端，插件把整张提示中文化（退路）

- 名字行：「Thunderfury, Blessed Blade of the Windseeker / 雷霆之怒，逐风者的祝福之剑」。
- 基础属性行：用中英两份官方界面字符串（GlobalStrings）做对照，例如 `+%d Stamina` 对应 `+%d 耐力`，按格式匹配英文行、提取数字、套进中文模板。
- 装备、使用、击中时的效果：用客户端法术说明的简中模板，把英文行里的数字填进去。
- 套装效果、需求等级、耐久、售价等同理。
- 难点：边角情况多，每个补丁要回归。提示以外的界面（角色面板、天赋、法术书、增益效果）仍然是英文，任务文本靠 WoWeuCN Plus。
- 分阶段做：① 名字双语 → ② 基础属性（价值高、难度中）→ ③ 效果描述 → ④ 套装等其他。

**结论：选路线 A。** 插件和伴侣程序的工作量都小得多，阅读体验也最好。路线 B 只在简中客户端不能用时才做。

### 4.1 免悬停英文名（插件，路线 A）

| 位置 | 显示 | 价值 | 备注 |
|---|---|---|---|
| 物品 / 法术提示 | 首行中文名下加英文名 | **高** | |
| 掷骰框（需求 / 贪婪） | 中文名下加英文名 | **高**：队友在聊天里说的是英文名，要能马上对上 | 副本内是否可改，待验证 |
| 拾取窗口 | 同上 | 高 | |
| 任务奖励选择 | 同上 | 中 | |
| 商人 / 拍卖行列表 | 同上 | 中 | 拍卖行可以加「用英文搜索」，方便对照别人的报价 |
| 专业配方和材料 | 同上 | 中 | |
| 目标框体 / 姓名板 | NPC 名加英文，例如 拉格纳罗斯（Ragnaros） | 中 | 副本内单位名是否加密，待验证 |
| 地名（小地图、进入区域时的大字） | 中文 + 英文 | 中 | 别人说 "meet at BRD" 时能对上 |
| 发出去的物品 / 法术链接 | **转成英文** | **高**：链接显示的是发送者客户端的语言，不转的话队友看到中文 | 参考 NativeLinks；副本内能否转换待验证，不行的话由回复助手自动带英文名 |
| 收到的英文链接 | 链接后附中文 | 中 | **只在副本外**有效；副本内由伴侣程序的覆盖层显示 |

- 格式可选：「中文 / English」或「中文（English）」，可以按界面单独开关。
- 性能：只在界面打开时查表，不影响帧数。无限只有 60 级以前的内容，名称数据大概几 MB，内存很小。
- 插件里只需要带**英文名**（按 ID 查），中文名客户端本来就有。

数据来源：
- **无限客户端自己的 DB2 表**（enUS 和 zhCN 各一份），用 CASC 工具解析。国服同步上线，**无限新增的内容也有官方简中**。
  - wago.tools 是否支持无限，待验证。
  - NPC 名是否在客户端数据里，待验证。
- 仓库里放数据生成脚本（`tools/build-data`），每个补丁后跟着客户端版本号重跑。
- 伴侣程序里放同一份完整的中英对照表（SQLite），给 AI 注入术语用。

### 4.2 来话：屏幕识字流程（伴侣程序）

1. **一次性设置**：
   - 在游戏里单独开一个「翻译」聊天标签，只勾队伍、团队、密语、说话、公会。
   - 打开聊天时间戳，字号调大，背景调深。
   - 在伴侣程序里框选这个聊天框的位置。
2. **截取**：每秒 2～5 次截这一小块区域，算画面指纹，没变化就跳过。区域很小，对游戏帧数基本没有影响。
3. **识字**：
   - Mac 用系统自带的 Vision 框架：本机运行、免费，能识别英文和多种欧洲语言，也能识别中文。
   - Windows 用系统自带的 Windows.Media.Ocr。
   - 识别置信度低时，可选把截图直接交给支持图片的模型。作者额度充足，可以默认开启。
4. **拆行和去重**：按坐标拆行，靠时间戳和「最近已处理的行」去重，处理聊天滚动和淡出。
5. **翻译和显示**：攒 300～500 ms 一批送去翻译，覆盖层显示「原文 / 译文」。物品名优先用官方对照表，不让 AI 自由发挥。

待验证：
- Vision 对魔兽聊天字体的识别准确率。简中客户端的聊天框用中文字体显示英文，要单独测。
- 覆盖层能不能盖在全屏模式的魔兽上面。不行的话游戏改用窗口化全屏，或者把覆盖层放在第二块屏幕上。

### 4.3 去话：回复助手（伴侣程序）

- 全局热键（例如 ⌥T）弹出输入框，用中文输入法输入 → 给出「正常版」「缩写版」两个英文候选，再附回译 → 回车复制，焦点切回游戏 → 你自己按 Enter、⌘V、Enter 发送。
- 全程不往游戏里发任何按键，副本里同样能用。
- 你在中文客户端里看到的都是中文名。回复时直接写中文名（例如「谁要雷霆之怒」），回复助手先用官方对照表换成英文名（Thunderfury），再翻译整句，保证名字和队友看到的一致。
- 插件里的离线快捷短语（A6）作为不开伴侣程序时的备选。

---

## 5. 伴侣程序技术选型（macOS 优先，常驻 200 MB 以内）

| 方案 | macOS | Windows | 中文输入法 | 截屏 / 识字 / 钥匙串 | 预估内存（Mac） | 结论 |
|---|---|---|---|---|---|---|
| **Tauri 2（Rust + 轻量 Web 界面）** | ✅ | ✅ | 网页控件，输入法完全正常 | Rust 可以直接调系统框架：objc2 系列绑定、screencapturekit、keyring；全局热键和剪贴板有官方插件 | **约 80～150 MB** | **推荐** |
| Swift 原生（Mac）+ 以后另写 Windows 版 | ✅ 最好 | ❌ 要重写 | 完美 | 原生最顺手 | 约 40～80 MB | 内存最省，但两套代码 |
| .NET + Avalonia | ✅ | ✅ | macOS 上的中文输入法支持一般 | 在 Mac 上调 Vision 和 ScreenCaptureKit 要自己做互操作，**不比 Rust 方便** | 约 80～150 MB | 不推荐 |
| Electron | ✅ | ✅ | 正常 | 能做 | 200～400 MB | **超预算，不选** |
| Python + Qt | ✅ | ✅ | 一般 | 能做 | 120～200 MB | 打包、签名麻烦，不选 |

**200 MB 合理吗？合理。** Tauri 在 Mac 上的内存估算：

| 组成 | 预估 |
|---|---|
| Rust 核心（截屏、调用识字、HTTP、SQLite 对照表） | 20～40 MB |
| 覆盖层窗口（WKWebView 网页进程） | 30～60 MB |
| 回复助手弹窗（和覆盖层共用网页进程，或者隐藏后复用） | 0～40 MB |
| 设置窗口（只在打开时存在，关掉就释放） | 30～60 MB |
| Vision 识字（临时占用） | 20～50 MB |
| **常驻合计（不开设置窗口）** | **约 80～150 MB** |

- Mac 的「活动监视器」里，网页进程是单独显示的，统计时要把它们加上。
- Windows 上的 WebView2 基于 Chromium，内存接近 Electron，可能逼近 200 MB，到时候再优化。
- 如果 Phase 0 实测 Mac 上超出预算，退路是改用 Swift 原生。

---

## 6. 多 AI 服务商兼容和 API key 管理

### 6.1 两种协议覆盖几乎所有服务商

| 协议 | 覆盖 |
|---|---|
| **OpenAI Chat Completions 兼容**（自定义 `base_url` + `model` + `key`） | OpenAI、DeepSeek、通义千问、Kimi、智谱 GLM、Google Gemini（OpenAI 兼容端点）、OpenRouter、Groq、Mistral、xAI，以及本地的 Ollama、LM Studio |
| **Anthropic Messages 原生** | Claude（默认 `claude-haiku-5-5`） |

- 设置界面：内置常用服务商的预设，再加一个「自定义 OpenAI 兼容」入口；有「测试连接」按钮。
- 「截图直接交给模型」需要服务商支持图片输入，不支持时自动退回本机识字。

### 6.2 key 的存放

- **存进操作系统钥匙串**：macOS 钥匙串、Windows 凭据管理器。配置文件里只放服务商、模型、base_url。
- 开发者可以用环境变量覆盖（例如 `WILDLINGUIST_API_KEY`）。
- 仓库层面：`.gitignore` 排除本地配置，开启 GitHub secret scanning 的 push protection；日志里绝不打印 key。
- key 只从用户电脑发到用户自己选的服务商，**伴侣程序不连任何我们自己的服务器**。

---

## 7. 翻译质量设计

1. **按需注入术语表**：先在本地匹配消息里出现的官方名和黑话，只把命中的那几条对照放进 prompt。
2. **中英双向的「60 级时代黑话对照表」**（社区可以贡献）：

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

3. **上下文**：把同一频道的最近几句一起发给模型。识字结果难免有错字，模型结合上下文能自动纠正。
4. **系统提示要点**：
   - 说明这是「魔兽世界：无限（60 级原版艾泽拉斯）」美服的聊天，文本来自屏幕识字，可能有错字。
   - 物品名、玩家名、数字原样保留。
   - 任何语言都译成中文，用国服术语，简短。
5. 覆盖层里**永远显示原文和译文对照**。

---

## 8. 成本

作者自用时成本不是问题（每月有 API 额度），可以全频道翻译、带更多上下文、默认开启截图直接交给模型。

给开源用户参考：Haiku 5.5 的定价是输入 $0.10 / 百万 token、输出 $0.50 / 百万 token（≤100K token 的请求；以官方定价页为准）。按每小时翻译 600 句估算，**每小时约 $0.03～0.14**。截图直接交给模型时，每张聊天框截图大约几百 token，只在画面变化时才发。仍然提供缓存、按频道开关、本地模型等省钱选项。

---

## 9. 风险清单

| 风险 | 应对 |
|---|---|
| 封号 | 见 §2.3：只做第 0、1 级；README 写清楚原理；**不读内存、不读进程、不发按键、不自动发言、插件和伴侣程序之间不通信** |
| 无限刚上线（2026-11-04），API 变动快 | 插件只用稳定 API，按客户端版本号做兼容检查，每个补丁跑回归 |
| 识字不准 | 聊天框设置指引（字号、背景、单独标签）；低置信度时把截图交给模型；原文对照 |
| 覆盖层盖不住全屏游戏 | 窗口化全屏，或者第二块屏幕 |
| 数据随补丁过期 | 数据生成脚本加 CI，按版本号发布 |
| 无限美服对简中客户端的支持 | ✅ 已确认可用；以后补丁若出问题，退回路线 B |
| 发出的链接在副本内转不了英文 | 回复助手自动把中文名换成英文；或者在插件里提示「这条链接对方会看到中文」 |
| 隐私 | 按频道开关；README 说明会把哪些文本发给你选的服务商；提供本地模型选项 |
| macOS 权限 | 首次运行引导用户授予「屏幕录制」权限，说明用途 |

---

## 10. 路线图

**Phase 0：技术验证（1～2 周，需要在作者的 Mac 上运行游戏）**
0. ~~在战网里把无限的文本语言切成简体中文，确认美服能正常使用~~ ✅ 已确认（作者当前就在用）。
1. **识字原型**：ScreenCaptureKit 截聊天框 + Vision 识字，测准确率和延迟，覆盖开放世界、地下城、团本和战斗中。
2. **Tauri 内存实测**：一个空壳程序加覆盖层加热键弹窗，确认 Mac 上常驻在 200 MB 以内。
3. **覆盖层**：测透明、置顶、鼠标穿透，能否盖在全屏和窗口化全屏的魔兽上。
4. **插件侧**：测副本内外的掷骰框、拾取窗口、姓名板能不能加英文名；测发出的链接在副本内外能不能转成英文。
5. ~~**数据管线**：从无限客户端导出 enUS 和 zhCN 的物品、法术、副本、区域表，查无限新内容的 zhCN 覆盖率。~~ ✅ 已完成：`tools/build_data.py` 从 wago.tools 拉 wowf 版本的 DB2 表，生成插件数据（物品 17482、法术 27225、地区 1140 条，游戏内约占 4.5 MB）。
6. （可选）`WoWChatLog.txt` 多久写入一次，仅作参考。

**Phase 1：纯插件版（不需要 AI，可以发 CurseForge / Wago）**
- A1 免悬停英文名，A2 发出的链接转英文，A3 收到的英文链接附中文，A4 反查，A5 黑话词典，A6 快捷短语。
- **v0.1 已写好，待游戏内实测**（`addon/WildLinguist`）：A1（鼠标提示、掷骰框、拾取窗口、拾取消息）、A2、A3、A4（物品、法术、地区）。
- **v0.2**：A5 黑话词典（`glossary/slang.txt`，232 条）。不用悬停，直接在聊天里的缩写后面加中文，如 `UBRS(黑上)`；`/wl` 也能双向查黑话。副本里的聊天插件读不到，留给伴侣程序。A6 未做。
- **v0.3**：NPC 名字（作者改主意：老外常提 NPC，很多中文名是音译，对不上就听不懂）。游戏数据表里 NPC 只有 189 条（名字由服务器下发），改用 pfQuest（MIT）的原版 NPC 中英表 9670 条，再用无限的 Creature 和 DungeonEncounter 表校正；还多了 105 个首领战名（含无限新加的首领）。用在三处：NPC 鼠标提示加英文；聊天里的英文 NPC 名、地名加中文（认得去掉头衔、只说姓、所有格、「Stormwind」这类简称）；`/wl` 能查 NPC。
- **v0.4**：聊天注释可以选范围（作者要求：别啥都翻译）。私聊、小队、团队、公会、说话/喊话、拾取消息，以及每个频道（综合、交易、寻求组队、自定义频道）都能单独关。`/wl chat` 列出来，点 [开]/[关] 切换。暴雪频道按频道 ID 认（换了主城的交易频道也是同一项），自定义频道按名字认。
- 验收：
  - 简中客户端里，掷骰框和拾取窗口的中文名旁直接显示英文名；
  - Shift+点击「雷霆之怒」发到队伍频道，队友看到的是 [Thunderfury, Blessed Blade of the Windseeker]；
  - `/wl 黑上` 显示 Upper Blackrock Spire (UBRS)；
  - 聊天里的 UBRS 后面直接显示「黑上」（改成免悬停）。

**Phase 2：伴侣程序（macOS 先行）**
- 2a 回复助手：热键 → 中译英 → 剪贴板。
- 2b 来话翻译：屏幕识字 → AI → 覆盖层，副本内外通用。
- 多服务商设置页、钥匙串存储、测试连接、屏幕录制权限引导。

**Phase 3：打磨和扩展**
- Windows 版、社区维护的黑话词典、本地模型一键配置。

---

## 11. 还需要拍板的决定

1. **Phase 0 的实测需要在你的 Mac 上跑游戏。** 我可以先把测试代码写好，你在本机运行，把结果（截图、数字）发回来。
2. ~~**名字的默认格式**~~：已定。`/wl` 结果用「中文 / English」；掷骰框、拾取窗口、鼠标提示里英文名单独一行，放在中文名下面；聊天链接后面用灰色括号补另一种语言。
3. ~~**第一个交付物**~~：已定，先做纯插件（Phase 1）。

---

## 参考来源

- 魔兽世界：无限：[World of Warcraft: Forever goes live globally November 4（暴雪）](https://worldofwarcraft.blizzard.com/en-us/news/24315820/world-of-warcraft-forever-goes-live-globally-november-4)；[Carve a New Path with World of Warcraft: Forever（暴雪）](https://worldofwarcraft.blizzard.com/news/24302093/)；[World of Warcraft: Forever（wiki）](https://warcraft.wiki.gg/wiki/WoW_Forever)；[《魔兽世界：无限》全球上线（凤凰网）](https://tech.ifeng.com/c/8xnYs1xxOBM)
- 无限的插件限制：[WoW Forever Addon Restrictions](https://wowforevertierlist.com/addons/restrictions)；[WoW Forever Addon Development Guide: Interface 16001](https://wowforeverguides.com/addons/developers)；[Patch 1.60.1 API changes](https://warcraft.wiki.gg/wiki/Patch_1.60.1/API_changes)；[Secret Values](https://warcraft.wiki.gg/wiki/Secret_Values)；[Combat Philosophy and Addon Disarmament in Midnight（暴雪）](https://news.blizzard.com/en-us/article/24246290/combat-philosophy-and-addon-disarmament-in-midnight)
- 暴雪对游戏外实时工具的态度：[Combat log changes with patch 10.2 — measures to prevent out-of-game overlays（Wowhead）](https://pt.wowhead.com/pt/news/combat-log-changes-with-patch-10-2-measures-to-prevent-out-of-game-overlays-335813)；[Blizzard says they'll crack down on combat overlays（PC Gamer）](https://www.pcgamer.com/wows-ui-arms-race-rages-on-as-blizzard-says-theyll-crack-down-on-sparkly-new-combat-overlays)；[Mein-MMO](https://mein-mmo.de/en/wow-has-introduced-a-nasty-trick-against-many-addons-and-programs,1057395)
- 聊天日志：[Warchest Companion（读无限的 WoWChatLog.txt）](https://github.com/spifft/warchest-companion)；[ForeverGuild（无限可能退出时才写入）](https://github.com/pacco971/ForeverGuild)；[LoggingChat](https://warcraft.wiki.gg/wiki/API_LoggingChat)
- 美服切简体中文客户端：[魔兽世界美服有中文吗（B 站）](https://www.bilibili.com/read/cv32060050/)；[国际服中文设置教程（B 站）](https://www.bilibili.com/read/cv22881332/)；[美服怀旧服选简中后无法登录（暴雪论坛）](https://us.forums.blizzard.com/en/wow/t/265438/1)；[Changing Your Text Language（暴雪客服）](https://us.support.blizzard.com/en/article/11417)
- 物品链接的语言：[NativeLinks（发出的链接转英文）](https://www.curseforge.com/wow/addons/nativelinks)；[LinkTranslate（收到的链接转成本地语言）](https://www.curseforge.com/wow/addons/link-translate)；[WoWInterface：链接文字由发送者客户端决定](https://wowinterface.com/forums/showthread.php?p=322803)
- 无限上的同类插件：[WoWeuCN Plus](https://www.curseforge.com/wow/addons/woweucn-plus)；[AzerLingo](https://www.curseforge.com/wow/addons/azerlingo)；[Forever Translate](https://www.curseforge.com/wow/addons/forever-translate)；[Dragoman](https://www.curseforge.com/wow/addons/dragoman)；[One World Translator](https://www.curseforge.com/wow/addons/one-world-translator)；[LamboGuide](https://www.curseforge.com/wow/addons/lamboguide)
- 技术参考：[Parley](https://www.curseforge.com/wow/addons/parley)；[BabelChat](https://www.curseforge.com/wow/addons/babelchat)；[Azeroth Companion](https://awesome.ecosyste.ms/projects/github.com%2Fnardo86%2Fazeroth-companion)
- Mac 支持：[World of Warcraft functionality on Macs](https://warcraft.wiki.gg/wiki/World_of_Warcraft_functionality_on_Macs)；[Mac-ever（为 Apple Silicon 上的无限做的插件）](https://www.curseforge.com/wow/addons/mac-ever)
- Tauri 内存：[tauri-apps/tauri#5889](https://github.com/tauri-apps/tauri/issues/5889)；[Tauri vs Electron 实测（DEV）](https://dev.to/gethopp/tauri-vs-electron-performance-bundle-size-and-the-real-trade-offs-1el4)
