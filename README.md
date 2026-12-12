# WildLinguist 中英对照

给在美服玩《魔兽世界：无限》（WoW: Forever）、用简体中文客户端的玩家。

用中文客户端打美服，常碰到这几件事：

- 队友打一串 `LF1M UBRS need tank, HOJ HR pst`，看不懂；
- 想说「谁要雷霆之怒」，不知道英文名叫什么；
- 你 Shift+点 发出去的物品链接是中文，老外看不懂。

WildLinguist 就是解决这些的。

## 两样东西，按需要装

|  | 游戏插件 | 伴侣程序 |
|---|---|---|
| 是什么 | 装进游戏的插件，跟别的插件一样 | 在电脑上单独运行的小程序（Mac 和 Windows） |
| 能做什么 | 物品、法术、NPC 旁边显示英文名；发出去的链接自动变成英文；聊天里的黑话、缩写后面加中文；游戏里中英互查 | 把别人说的英文翻成中文，副本里也能用；把你想说的中文变成英文；查单词 |
| 花钱吗 | 免费 | 翻译要用 AI，需要你自己的 AI 账号，用多少付多少，一般一小时几美分。只查词的话免费 |
| 好装吗 | 复制一个文件夹，5 分钟 | 下载安装包，双击安装，5 分钟 |

两个互不依赖，只装一个也能用。**建议先装插件**，玩一阵还想看懂聊天，再装伴侣程序。

---

## 一、游戏插件

### 装上以后能看到什么

- **鼠标提示**：物品、法术、NPC 的中文名下面多一行浅蓝色的英文名。
- **拾取窗口和掷骰框**：不用把鼠标移上去，中文名下面直接显示英文名。
- **发出去的链接自动变英文**：Shift+点「雷霆之怒」发到队伍里，队友看到的是 [Thunderfury, Blessed Blade of the Windseeker]。
- **聊天里的黑话加中文**：`LF1M UBRS need heals, pst` 显示成 `LF1M(缺1人) UBRS(黑上) need heals(治疗), pst(私聊我)`。收录了两百多条，副本、团本、组队、拾取、买卖、职业、战斗、聊天缩写都有。
- **聊天里的人名、地名加中文**：`anyone seen Hogger?` 显示成 `anyone seen Hogger(霍格)?`。老外常说半个名字（`VanCleef`、`Drakkisath`、`Mankrik's wife`），也认得出来。
- **聊天里的链接补另一种语言**：英文链接后面加中文名，中文链接后面加英文名。
- **中英互查**：输入 `/wl 炉石` 查英文，`/wl hearthstone` 查中文，`/wl 黑上` 能查到 UBRS，`/wl 出售` 能查到 WTS。点结果里的英文会填进聊天框。

名字不是机器翻译的，都是官方译名：物品、法术、地名来自游戏自己的数据，NPC 名来自整理好的原版中英对照表。

> 副本里的聊天，暴雪不让插件读，所以聊天里加中文这几项在副本里不起作用（鼠标提示、拾取、掷骰、发链接照常）。想在副本里看懂聊天，要用伴侣程序。

### 安装插件

1. **下载**：在这个项目的 GitHub 页面，点绿色的「Code」按钮 →「Download ZIP」，下载后解压。
2. **找到游戏的插件文件夹**：打开战网，选《魔兽世界：无限》，点「开始游戏」旁边的齿轮 →「在访达中显示」（Windows 是「在资源管理器中显示」），然后依次打开 `_forever_` → `Interface` → `AddOns`。没有 `AddOns` 文件夹就自己新建一个。
3. **复制**：把解压出来的 `addon` 文件夹里的 `WildLinguist` 文件夹，整个复制进 `AddOns`。

   复制完应该是 `AddOns/WildLinguist/WildLinguist.toc`，中间不要多一层文件夹。
4. **完全退出游戏，再重新进**。
5. 在选角色的界面，点左下角的「插件」，确认 WildLinguist 打了勾。如果写着「过期」，把上面的「加载过期插件」勾上。

### 设置

所有开关都在设置面板里点，不用记命令。三种打开方法：

- 在聊天框输入 `/wl`；
- Esc →「选项」→「插件」→「WildLinguist 中英对照」；
- 点小地图旁边的插件按钮。

不想让某些聊天加中文（比如交易频道太吵），在面板右边取消勾选就行。私聊、小队、团队、公会、说话/喊话、拾取消息，以及每个频道，都能单独开关。

<details>
<summary>给喜欢打命令的人：全部命令</summary>

| 命令 | 作用 |
| --- | --- |
| `/wl` | 打开设置面板 |
| `/wl help` | 帮助和各项开关的状态 |
| `/wl 雷霆之怒` | 查英文名（输入英文就查中文） |
| `/wl ubrs`、`/wl 黑上` | 查黑话缩写 |
| `/wl chat` | 看哪些聊天加注释，点 [开]/[关] 切换 |
| `/wl chat 2 off`、`/wl chat 交易 off` | 关掉一个频道（写频道编号或名字） |
| `/wl chat 公会 off` | 关掉一类聊天：`私聊` whisper、`小队` party、`团队` raid、`公会` guild、`说话` say、`拾取` loot |
| `/wl chat all off`、`/wl chat all on` | 全部关掉（之后再进的频道也不加）、全部恢复 |
| `/wl opt` | 看开关，点 [开]/[关] 切换 |
| `/wl opt outgoing off` | 关掉一项：`tooltip` 鼠标提示、`loot` 拾取和掷骰框、`outgoing` 发出的链接、`incoming` 聊天链接补名、`names` 聊天里的 NPC 名和地名、`slang` 黑话加中文 |

</details>

---

## 二、伴侣程序

伴侣程序是电脑上单独运行的一个小程序，开着以后常驻在 Mac 屏幕顶上的菜单栏，或者 Windows 右下角的通知区域（图标是一个「译」字气泡）。它不碰游戏，只「看」你屏幕上框出来的那一小块聊天框，所以副本里也能用。

下面的快捷键都是默认的，在设置里能改。Mac 上 <kbd>Alt</kbd> 就是 <kbd>⌥ Option</kbd>，<kbd>Ctrl+V</kbd> 是 <kbd>⌘V</kbd>。

### 回复助手：把中文变成英文

在游戏里按 <kbd>Alt+T</kbd>，弹出一个输入框。打中文，比如「黑上还缺个坦，来的密我」，按回车，给你两个英文版本：

- **正常版**：`LF1M tank for UBRS, whisper me if you want to come`
- **缩写版**：像老玩家那样说，`LF1M UBRS need tank pst`

每个版本下面都有一句翻回来的中文，看看意思对不对。选一个按回车，它会自动复制并回到游戏，你在游戏里按 <kbd>回车</kbd> 打开聊天框，<kbd>Ctrl+V</kbd> 粘贴，再按 <kbd>回车</kbd> 发出去。

物品、法术、NPC、地名和黑话按官方对照表换成英文，不让 AI 自己编。太长（超过游戏一条消息的 255 个字符）会提醒你。

<img src="docs/images/reply.png" width="420" alt="回复助手：输入中文，给出正常版和缩写版两个英文版本">

### 看懂聊天：三个挡位

在屏幕上框住游戏的聊天框，伴侣程序每隔不到一秒看一眼，有新消息就把别人说的英文送去 AI，结果显示在一个半透明的小窗口（覆盖层）里。挡位在设置、菜单栏图标或者覆盖层上随时换：

**全翻译**：每句英文都翻成中文。英文不太行的选这个。

<img src="docs/images/overlay-full.png" width="420" alt="全翻译：每句都翻成中文">

**AI 辅助**：给能看懂一些英文、但看不懂黑话和弦外之音的人。原文照常显示，下面一行是 AI 的说明：这句话想干什么、是什么语气（开玩笑、反话、吐槽、着急、骂人……），黑话顺带讲清楚。一看就懂的消息不加说明，也不显示。

<img src="docs/images/overlay-assist.png" width="420" alt="AI 辅助：原文下面一行讲意图和语气">

**词典辅助**：不读聊天，也不用 AI，覆盖层变成一个查词框，见下一节。

另外：

- **只翻你框住的地方**。可以框好几块（比如一个队伍聊天窗口、一个密语窗口），每块单独开关。框外面的画面它不看。
- 中文消息、你自己说的话不翻。
- **关键词提醒**：填上 `UBRS`、`黑莲花` 这样的词，提到它的消息会标成金色，交易这类公共频道还可以只看提到它的。
- 按 <kbd>Alt+Shift+T</kbd> 暂停 / 继续。

### 查词（词典辅助挡位）

按 <kbd>Alt+Shift+T</kbd> 打开查词框，输入英文或中文都行，不用 AI、不联网、不花钱。

先查游戏黑话，再查游戏里的名字（物品、法术、NPC、地名），最后查普通词典（3.7 万个常用词）。所以查 `ninja`，第一条是黑话「黑装备」，词典里的「日本武士」排在后面；查「奥格瑞玛」能得到 `Orgrimmar`。只打一半也会列出开头相同的词，点一条就复制它的英文。

<img src="docs/images/overlay-lookup.png" width="420" alt="查词：ninja 先显示黑话「黑装备」，再显示词典释义">

查词时覆盖层要能点、能打字，所以这个挡位下「锁定」按钮是灰的。在框里打字时再按一次 <kbd>Alt+Shift+T</kbd> 就关掉。

### AI 账号和费用

翻译和回复要用 AI。这个项目是开源的，不提供 AI，**每个人用自己的 AI 账号**：

1. 去一家 AI 服务商的网站注册，充一点钱（一般几美元就能用很久）。
2. 在网站上创建一个 **API key**：一串像密码一样的字符，伴侣程序拿它以你的名义用 AI，费用记在你的账上。
3. 把 key 粘贴进伴侣程序的设置里。设置里有「去服务商网站拿 key」的按钮，会直接打开对应的网页。

API key 跟密码一样，不要发给别人，也不要贴到网上。

**支持哪些服务商**：Claude（默认，用 Haiku 5.5，又快又便宜）、OpenAI、DeepSeek、Google Gemini、通义千问、Kimi、智谱 GLM、OpenRouter，以及在自己电脑上跑的 Ollama（免费，但要电脑够强）。其他兼容 OpenAI 接口的服务也能填。

**大概花多少**：按作者估算，默认的 Claude Haiku 5.5 翻一小时聊天（按每小时几百句算）大约 3～14 美分，回复助手用一次不到 1 美分。设置里能看到今天和累计用了多少、大约花了多少钱，具体以服务商的账单为准。查词完全免费。

### 安装伴侣程序

去 [**Releases 页面**](https://github.com/Antonidasw/WildLinguist/releases/latest) 下载最新版。（那里还没有安装包的话，可以照最后「给开发者」里的步骤自己编译。）

**Windows**（Windows 10 2004 版或更新、Windows 11）

1. 下载 `WildLinguist_…_x64-setup.exe`，双击运行。不用管理员权限，装在你自己的用户文件夹里，开始菜单里会有 WildLinguist。
2. 第一次运行会弹蓝色的「Windows 已保护你的电脑」：点「**更多信息**」→「**仍要运行**」。这是因为安装包没有花钱买的开发者签名，不是病毒。
3. 以后升级：下载新版安装包直接装，设置和 key 都会保留。卸载在「设置 → 应用」里。

**Mac**（macOS 14 或更新，Apple 芯片和 Intel 都行）

1. 下载 `WildLinguist_…_universal.dmg`，双击打开，把 **WildLinguist** 拖进「应用程序」。
2. 第一次打开会说无法打开或「无法验证开发者」：先点「完成」关掉提示，然后去「**系统设置 → 隐私与安全性**」，往下翻到安全性那里，点 WildLinguist 旁边的「**仍要打开**」，输入开机密码确认。只有第一次需要。这是因为安装包没有苹果开发者签名。

### 第一次设置

第一次打开会弹出设置窗口：

1. **选 AI 服务商，粘贴 API key**，点「测试连接」，看到「连接成功」就好了。
2. **（只有 Mac）开屏幕录制权限**：点「去开启」，在「系统设置 → 隐私与安全性 → 屏幕与系统录音」里打开 WildLinguist，然后点菜单栏的「译」图标 →「退出」，再重新打开伴侣程序。
3. **框住聊天框**：点「框选翻译区域」，在游戏的聊天框上拖一个框。框好以后，设置页会显示认出来的文字，标「译」的行就是会翻译的。
4. 选好挡位，点「开始翻译」（词典辅助挡位是「打开查词框」，不用框选）。

**游戏里这样设置，认字更准：**

- 单开一个聊天窗口专门翻译：在聊天标签上点右键 →「创建新窗口」，只勾你想看的频道（小队、团队、密语……），交易、综合这种刷屏的别勾，然后框住这个窗口。
- 打开聊天时间戳：Esc →「设置」→「社交」→「聊天时间戳」。
- 聊天字体调大一点，背景调深一点（聊天标签右键 →「底色」）。
- 游戏用「窗口化全屏」，覆盖层才能盖在游戏上面。

**覆盖层怎么用**：拖顶上的标题条移动，拖边缘改大小。点「锁定」以后鼠标会穿过它点到游戏里，标题条也藏起来；要解锁，点菜单栏 / 通知区域的「译」图标，把「锁定覆盖层」的勾去掉。

---

## 常见问题

**会不会封号？**
插件只用暴雪开放给插件的正常功能，跟其他聊天、鼠标提示类插件一样。伴侣程序完全不碰游戏：不读游戏内存，不改游戏文件，不替你按键，也不替你发言。它截屏用的是系统给截图、直播软件用的功能，而且只截你框住的那一小块。任何第三方工具都没法百分之百保证，但它做的事和截图软件、直播软件是一样的。

**副本里能用吗？**
伴侣程序能，它看的是屏幕，不是游戏数据。插件的聊天加中文在副本里不起作用（暴雪限制），鼠标提示、拾取、掷骰、发链接照常。

**我的聊天会发到哪里？**
只发给你自己选的那家 AI 服务商，而且只有框里认出来的文字和你在回复助手里打的话，截图本身不发。伴侣程序不连别的任何服务器。查词挡位什么都不发。

**覆盖层盖不住游戏 / 看不到。**
把游戏改成「窗口化全屏」。还是不行的话，看看是不是关掉了：点「译」图标 →「翻译聊天」。

**翻译漏了几句，或者认错字。**
按上面「游戏里这样设置」调一下：单开聊天窗口、开时间戳、字大一点、背景深一点。框好以后可以在设置里点「看看识别出什么」检查。

**翻译太慢。**
先看设置里的「速度」，它记着最近每一步花了多久：
- **「AI 翻译」慢**（超过 3 秒）：换个快的模型，比如默认的 claude-haiku-5-5，或者 gemini-2.5-flash、deepseek-chat。会「深度思考」的模型（名字里常带 reasoner、thinking、pro）慢很多。伴侣程序已经会叫 OpenAI、Gemini 这类模型少想一点，但有的模型关不掉。
- **「原文到译文」比「AI 翻译」慢很多**：聊天太多，在排队等 AI。少框几个区域，交易、综合这种刷屏频道别框（看上面「游戏里这样设置」）。
- **「识字」慢**（超过 1 秒）：框小一点，只框聊天框；电脑太忙的时候也会慢。

另外，伴侣程序每 0.25 秒看一眼聊天框，有变化、停稳了才识字，所以新消息大约半秒后出原文。设置里的「扫描频率」可以调快或调慢。

**用 GeForce NOW（云游戏）玩，能用吗？**
插件不能用：GeForce NOW 上只能装英伟达挑过的插件，自己装的进不去。伴侣程序能用，它只看屏幕，不管游戏在哪里跑：
- 伴侣程序要装在开 GeForce NOW 的那台电脑上（Mac 或 Windows 的应用、浏览器都行）。在电视、手机、平板上玩就用不了。
- 云游戏传过来的是压缩过的视频，小字会糊。把 GeForce NOW 的画质和分辨率调高，游戏里聊天字号调大，认字会准很多。
- 回复助手复制的英文粘贴进游戏：**Mac 上要按 Ctrl+V**，不是 ⌘V；Windows 照常 Ctrl+V。要 GeForce NOW 应用 2.0.41 以上。
- 查词框不受影响。

**快捷键没反应。**
可能被别的程序占用了，设置里会提示。换一个组合键就行。

**Windows 提示「没装文字识别」。**
打开 Windows 的「设置 → 时间和语言 → 语言和区域」，给中文和英语都装上「光学字符识别」。

**Windows 上找不到「译」图标。**
点任务栏右下角的 ^ 小箭头，图标常被收在里面。伴侣程序每次打开都会弹出设置窗口，就是为了让你知道它已经在运行了；再双击一次程序也只会把设置窗口叫出来，不会开两个。

**Windows 上截图、录屏里看不到覆盖层。**
这是故意的：覆盖层和回复窗口不进截图，免得伴侣程序把自己的译文当成聊天又读一遍。设置窗口只在翻译运行时才不进截图。认出来的文字可以在设置页点「复制」，直接贴给别人看。

**Windows 打开后窗口一片空白。**
安装程序会自动装微软的「Microsoft Edge WebView2 Runtime」，装的时候没联网就会缺。去微软官网下载「WebView2 Runtime」装上就好（Windows 11 自带）。

**Mac 每次升级，又要给一次权限。**
正常。安装包没有苹果开发者签名，每个新版本系统都会再问一次屏幕录制权限和钥匙串访问，允许就行。如果设置里还显示没开，在系统设置里把旧的 WildLinguist 删掉再加一次。

---

## 隐私

- **API key 存在系统钥匙串里**（Mac 的钥匙串、Windows 的凭据管理器），不写进任何文件，只发给你选的那家服务商。
- **发给 AI 的只有两样**：框里认出来的聊天文字（带上前面几句，让 AI 知道在聊什么），和你在回复助手里打的话。认字在你电脑上用系统自带的功能完成，截图不发出去。
- 设置和用量统计（只有数字）存在 `settings.json` 和 `usage.json` 里，位置是 Mac 的 `~/Library/Application Support/app.wildlinguist.companion/`、Windows 的 `%APPDATA%\app.wildlinguist.companion\`。里面没有 key。

## 帮忙补黑话

黑话词典在 [glossary/slang.txt](glossary/slang.txt)，一行一条，文件开头写了格式。漏了词、解释不对，欢迎直接改这个文件提交，或者开个 issue 告诉我们。

---

## 给开发者

设计和调研记录在 [docs/research.md](docs/research.md)。插件 v0.5（`addon/`），伴侣程序 v0.1（`companion/`，Tauri 2）。

**插件**只用暴雪给插件的正常接口：鼠标提示用 TooltipDataProcessor，改发出的文字用聊天框发送前的事件 `ChatFrame.OnEditBoxPreSendText`，拾取窗口和掷骰框只是在暴雪的框上加一行字。

**伴侣程序**：
- 截屏：Mac 用 ScreenCaptureKit，Windows 用 GDI（BitBlt），都只截框选的那块。认字：Mac 用 Vision；Windows 用 Windows.Media.Ocr，中文、英文各认一遍再按位置合并。
- Windows 上覆盖层和回复窗口用 SetWindowDisplayAffinity 排除在截图之外；框选区域记下所在屏幕的缩放比例，多块屏幕缩放不同也能算对像素位置。
- 速度：AI 还在回答时，后面的新消息先排着，下一个请求一起发（一次最多 20 句），不会一句一个请求越排越长。读屏分两步：每 0.25 秒看一眼框住区域的字的像素（闲 10 秒后每 0.5 秒），有变化并且停稳了才识字，这样认到的新消息马上算数；一直在变（视频噪点、聊天框后面的画面）就最多一秒识一次，认到两次才算数。OpenAI 接口的模型会带上 `reasoning_effort`（依次试 none、minimal、low，被拒就退一档或不带），Claude 带 `effort: low`；哪个模型拒了什么会记住，之后不再多试。Windows 的中文、英文两遍识字同时跑。设置页「速度」显示最近 20 次识字、AI 回答、原文到译文、回复助手各花多久（只在内存里）。
- 开发时可以用环境变量 `WILDLINGUIST_API_KEY` 提供 key。
- 自己编译：装 [Rust](https://rustup.rs) 和打包工具 `cargo install tauri-cli --version "^2" --locked`，在 `companion/src-tauri` 里跑 `cargo tauri build`，安装包在 `target/release/bundle/` 下（Mac 还要先 `xcode-select --install`，Windows 要 Visual Studio 的 C++ 编译工具）。
- 发版：把 `companion/src-tauri/tauri.conf.json` 和 `Cargo.toml` 里的版本号改成新的，提交后推一个同名标签（比如 `git tag v0.2.0 && git push origin v0.2.0`）。GitHub Actions（`.github/workflows/release.yml`）先检查标签和两处版本号一致，再打出 Windows 安装包和 Mac 的 dmg，放进一个草稿 Release，说明文字取自 `.github/release-notes.md`。在 Releases 页面检查后点发布。改了伴侣程序的 PR 也会跑一遍打包，安装包在那次运行页面的 Artifacts 里，可以先下载试装。
- Windows 也能用 GNU 工具链编译（要 [WinLibs](https://winlibs.com) 的 MinGW），那样要把 `target\release` 里的 `WebView2Loader.dll` 和 exe 放在同一个文件夹。

**数据和工具**：
- `python3 tools/build_data.py`：从 [wago.tools](https://wago.tools) 下载无限最新的游戏数据表（无限缺的老物品名用怀旧服的补），再下载固定版本的 pfQuest NPC 表，生成 `addon/WildLinguist/Data/*.lua`（物品、法术、地区、NPC，以及聊天里认名字用的 `Mentions.lua`）。游戏更新后跑一次再提交。
- `python3 tools/build_glossary.py`：把 `glossary/slang.txt` 生成 `addon/WildLinguist/Data/Slang.lua`。改了黑话词典后跑。
- `python3 tools/build_companion_data.py`：从插件数据生成伴侣程序的对照表 `companion/src-tauri/data/names.tsv`。改了插件数据后跑。伴侣程序直接读 `glossary/slang.txt`，不用另外生成。
- `python3 tools/build_dictionary.py`：下载 ECDICT（约 66 MB，也可以用 `--input` 指定已经下好的 `ecdict.csv`），挑出常用词，去掉医学、化学、计算机之类的专业释义，生成查词用的 `companion/src-tauri/data/dictionary.tsv`（约 2 MB）。

**测试**：
- 插件：`lua5.1 tests/run.lua`。用 `tests/wow_stubs.lua` 模拟游戏接口，载入真实数据跑，也会检查黑话数据和伴侣程序的对照表是不是最新的。
- 伴侣程序：`cd companion/src-tauri && cargo test`；`cargo tauri dev` 带界面运行。Rust 代码在 `src/`，界面是 `companion/ui/` 里的纯 HTML/JS，不用 Node。截屏和认字在 `src/capture/`（`macos.rs`、`win.rs`），Windows 的截屏认字测试要在真 Windows 上跑。

## 许可证

代码使用 [MIT 许可证](LICENSE)。

- `addon/WildLinguist/Data/` 和 `companion/src-tauri/data/` 里的物品、法术、NPC、地区名是暴雪的游戏数据，版权归暴雪娱乐所有，不在 MIT 许可范围内。
- NPC 列表整理自 [pfQuest](https://github.com/shagu/pfQuest)（MIT 许可，© 2017-2021 Eric Mauser (Shagu)），许可全文在 `addon/WildLinguist/Data/Npcs.lua` 开头。
- 查词用的通用词典 `companion/src-tauri/data/dictionary.tsv` 取自 [ECDICT](https://github.com/skywind3000/ECDICT)（MIT 许可，© 2025 Linwei），许可全文在这个文件开头。
