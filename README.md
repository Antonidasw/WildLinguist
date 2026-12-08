# WildLinguist

给在美服玩《魔兽世界：无限》（WoW: Forever）的中文玩家用的插件。客户端用简体中文，插件补上官方英文名，这样就能跟英文玩家说同一个名字。

分两部分，各自独立，可以只装插件：

- **插件**（v0.5，`addon/`）：游戏里补英文名、给黑话加中文。不用 AI，不用配 key。
- **伴侣程序**（v0.1，`companion/`，Mac 和 Windows）：回复助手把你的中文变成英文；聊天翻译读你框选的聊天框，把别人的英文翻成中文，副本里也能用。要用你自己的 AI key。见[伴侣程序](#伴侣程序)。

设计和调研记录在 [docs/research.md](docs/research.md)。

## 插件功能

- **鼠标提示**：物品、法术和 NPC 的中文名下面，多一行浅蓝色的英文名。
- **拾取窗口、需求/贪婪掷骰框**：中文名下面直接显示英文名，不用悬停。
- **发出的链接自动换成英文**：Shift+点击物品或法术发到聊天里，队友看到的是英文名（比如 [Thunderfury, Blessed Blade of the Windseeker]），不是一串他们看不懂的中文。
- **聊天里的链接补另一种语言**：英文链接后面加灰色的中文名，中文链接（比如拾取消息）后面加英文名。副本里的聊天暴雪不让插件读，这一项在副本里不起作用。
- **聊天里的英文 NPC 名、地名加中文**：`anyone seen Hogger?` 会显示成 `anyone seen Hogger(霍格)?`。老外常说半个名字，这些也认得：`Drakkisath`（达基萨斯将军）、`VanCleef`（艾德温·范克里夫）、`Rend Blackhand`（大酋长雷德·黑手）、`Mankrik's wife`、`stormwind`、`the barrens`。为了不误标普通英文，只有一个单词的 NPC 名要写成大写开头（`Hogger` 认，`hogger` 不认），副本首领和地名不限大小写。副本里不起作用。
- **黑话、缩写加中文**：聊天里的 `LF1M UBRS need heals, pst` 会显示成 `LF1M(缺1人) UBRS(黑上) need heals(治疗), pst(私聊我)`。词典有两百多条，覆盖副本、团本、主城、组队、拾取分配、买卖、职业天赋、战斗和聊天缩写。和链接补名一样，副本里不起作用。
- **选哪些聊天加注释**：上面三项（链接补名、NPC 名和地名、黑话）默认所有聊天都加。不想要的可以关：私聊、小队、团队、公会、说话/喊话、拾取消息，还有每个频道（综合、交易、寻求组队、自定义频道）都能单独关。在设置面板里勾选就行。交易频道在哪个主城都算同一项。
- **设置面板**：所有开关都能点，不用打命令。三种打开方式：输入 `/wl`；Esc →「选项」→「插件」→ WildLinguist 中英对照；或者点小地图旁边的插件按钮。
- **`/wl` 中英互查**：`/wl 炉石` 查英文，`/wl hearthstone` 查中文，覆盖黑话、物品、法术、NPC、地区和副本。`/wl 黑上` 能查到 UBRS，`/wl 出售` 能查到 WTS，回话时不会拼就查。点结果里的英文，会填进聊天框；Shift+点放物品链接。

名字不是机器翻译。物品、法术、地区来自游戏自己的数据表（简中和英文两套）。NPC 名字大部分不在游戏数据表里（由服务器发给客户端），所以用开源插件 [pfQuest](https://github.com/shagu/pfQuest) 整理的原版 NPC 中英对照，再用无限数据表里有的 NPC 和副本首领名校正（比如旧译「绿皮队长」改成现在的「绿皮船长」）。少数 NPC 的中文可能还是旧译名，鼠标提示里的中文名一定以游戏为准。

## 安装插件

1. 把 `addon/WildLinguist` 整个文件夹复制到无限的插件目录：
   - Mac：`/Applications/World of Warcraft/_forever_/Interface/AddOns/`
   - Windows：`World of Warcraft\_forever_\Interface\AddOns\`

   找不到的话，在战网里选《魔兽世界：无限》，点齿轮 →「在访达中显示」（Windows 是「在资源管理器中显示」）。
   复制完应该是 `AddOns/WildLinguist/WildLinguist.toc`，不要多套一层文件夹。
2. 完全退出游戏再进（新装的插件 `/reload` 不一定认）。
3. 在角色选择界面左下角的「插件」里确认 WildLinguist 已勾选。如果显示「过期」，勾选「加载过期插件」。

## 插件命令

设置面板里都能点，下面这些命令是给习惯打字的人用的。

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

## 插件安全

插件只用暴雪提供给插件的正常接口：改鼠标提示用 TooltipDataProcessor，改发出的文字用聊天框发送前给插件留的事件 `ChatFrame.OnEditBoxPreSendText`，拾取窗口和掷骰框只是在暴雪的框上加一行字。不读写游戏内存，不自动发消息，不替你点任何按钮。

## 伴侣程序

在电脑上单独运行的小程序，常驻在 Mac 的菜单栏或 Windows 任务栏右下角的通知区域（图标是一个「译」字气泡）。它和插件互不通信，只装其中一个也能用。下面的快捷键按 Mac 写，Windows 上 <kbd>⌥</kbd> 是 <kbd>Alt</kbd>，<kbd>⌘V</kbd> 是 <kbd>Ctrl+V</kbd>。

### 功能

- **回复助手**：在游戏里按 <kbd>⌥T</kbd> 弹出输入框，打中文（比如「谁要雷霆之怒，roll 一下」），回车后给出两个英文版本：正常版和缩写版（像 `anyone need Thunderfury? roll`），每个都附一句回译，方便你确认意思没跑。选一个按回车，自动复制并回到游戏，你在游戏里按 <kbd>⏎</kbd> <kbd>⌘V</kbd> <kbd>⏎</kbd> 发出去。物品、法术、NPC、地名和黑话按官方对照表换成英文，不让 AI 自己编。超过 255 个字符（游戏一条消息的上限）会提醒你。
- **聊天翻译**：在屏幕上框住游戏的聊天框，伴侣程序每 0.7 秒看一眼框里的画面，有新消息就在本机识别文字，把别人说的英文送去翻译，结果显示在一个半透明的覆盖层里。
  - **三个挡位**，在设置、托盘菜单或覆盖层上换：
    - **全翻译**：每句英文都翻成中文。默认只显示「谁：译文」，想看原文在设置里勾「显示原文」。
    - **AI 辅助**：给看得懂一些英文的人。原文照常显示，下面一行是 AI 的说明：这句话想干什么、是什么语气（开玩笑、反话、吐槽、着急、骂人……），黑话顺带讲清楚。比如 `nice pull lol` 下面是「反话：嘲讽有人乱拉怪（pull）」，`LF1M UBRS need tank, HOJ HR pst` 下面是「在招坦克打黑上（UBRS）；正义之手（HOJ）已被预定，别 roll；想去就密他」。一看就懂的消息和中文消息不显示。
    - **词典辅助**：不读聊天，覆盖层变成查词框，见下面的「查词」。
  - 说话内容里有中文就不翻（频道前缀、插件注释和物品链接不算）。
  - **关键词提醒**：填 `UBRS`、`黑莲花` 这类词，命中的消息标成金色；公共频道可以只看命中的。
  - **只翻你框选的区域**。可以框多个（比如一个队伍窗口、一个密语窗口），每个单独开关。框外的画面不截取、不识字、不发出去。
  - 框里也不是每行都翻：中文的行、你自己说的话、看不出是聊天的行都跳过。
  - 副本里照样能用：它看的是屏幕，不是游戏数据。
  - <kbd>⌥⇧T</kbd> 暂停 / 继续。覆盖层可以拖动、改大小，锁定后鼠标点得穿。
- **查词**（「词典辅助」挡位）：按 <kbd>⌥⇧T</kbd> 打开查词框，输入英文或中文。先查游戏黑话，再查游戏里的名字（物品、法术、NPC、地名），最后查通用词典（[ECDICT](https://github.com/skywind3000/ECDICT) 里最常用的约 3.7 万个词）。比如查 `ninja`，第一条是黑话「黑装备」，词典里的「日本武士」排在后面；查「奥格瑞玛」得到 `Orgrimmar`。英文变形也认（`pulled` 会找到 `pull`），打一半会列出开头相同的词。点一条就复制它的英文。不读聊天、不用 AI、不联网、不花钱。查词时覆盖层要能点、能打字，所以这个挡位不能锁定；在框里打字时再按一次 <kbd>⌥⇧T</kbd> 就关掉。
- **用量统计**：设置里能看今天和累计用了多少 token，估算花了多少钱。
- **AI 服务商随便选**：Claude（默认 Haiku 5.5，便宜又快）、OpenAI、DeepSeek、Google Gemini、通义千问、Kimi、智谱 GLM、OpenRouter、本机的 Ollama，或者任何 OpenAI 兼容接口。模型和接口地址都能改，设置里有「测试连接」。

### 安装（Mac，从源码编译）

要求 macOS 14 以上。现在还没有打包好的下载，需要自己编译，大约十分钟：

1. 装命令行工具：`xcode-select --install`
2. 装 Rust：照 [rustup.rs](https://rustup.rs) 上的一行命令装，装完重开终端。
3. 装 Tauri 命令行：`cargo install tauri-cli --version "^2" --locked`
4. 编译：
   ```sh
   cd companion/src-tauri
   cargo tauri build
   ```
5. 把 `companion/src-tauri/target/release/bundle/macos/WildLinguist.app` 拖进「应用程序」文件夹，打开。

### 安装（Windows，从源码编译）

要求 Windows 10（2004）以上。装好 [Rust](https://rustup.rs)（MSVC 或 GNU 工具链都行，GNU 还要 [WinLibs](https://winlibs.com) 的 MinGW），然后：

```powershell
cd companion\src-tauri
cargo build --release --locked --features tauri/custom-protocol
```

用 GNU 工具链时，把 `target\release` 里的 `wildlinguist-companion.exe` 和 `WebView2Loader.dll` 放进同一个文件夹，双击 exe。

- 截屏用 GDI，识字用 Windows 自带的文字识别（中文和英文各读一遍再合并），都在本机完成。要用 Windows 中文和英语语言包里的「光学字符识别」，没装的话识别时会提示怎么装。
- 覆盖层和回复窗口不会出现在截图和录屏里，免得伴侣程序读到自己的译文。设置窗口只在翻译运行时不出现；暂停翻译时可以正常截图。识别结果也可以在设置页点「复制」，直接贴出来。
- 多块屏幕、缩放比例不同（比如一块 100%、一块 150%）也能用，框选区域会记住它所在屏幕的缩放。
- 每次打开都会弹出设置窗口：Windows 常把托盘图标收起来，这样能看到它已经在运行。再双击 exe 也只会把设置窗口叫出来，不会开第二个。

### 第一次打开

第一次打开会弹出设置窗口：

1. **选 AI 服务商，粘贴你的 API key**（「去服务商网站拿 key」会打开对应的网页），点「测试连接」。
2. **开屏幕录制权限**（聊天翻译要用，只有 Mac 需要）：点「去开启」，在 系统设置 → 隐私与安全性 → 屏幕与系统录音 里打开 WildLinguist，然后从菜单栏图标退出伴侣程序再重新打开。
3. **框选翻译区域**：点「框选翻译区域」，在游戏的聊天框上拖一个框。框好后设置页会显示识别出来的文字，带「译」的就是会被翻译的行。
4. 点「开始翻译」。

游戏里这样设置，识别更准：

- 在聊天标签上点右键 →「创建新窗口」，只勾想翻译的频道（小队、团队、密语……），交易、综合这类刷屏的不勾，然后框选这个窗口。
- 打开聊天时间戳（Esc →「设置」→「社交」→「聊天时间戳」）。有时间戳，伴侣程序才分得清哪些是新消息。
- 聊天字号调大一点，底色调深一点。
- 游戏用「窗口化全屏」，覆盖层才能盖在游戏上面。

几点说明：

- 编译出来的程序没有苹果开发者签名，只在你自己的电脑上用没问题。每次重新编译，系统可能会再问一次屏幕录制权限和钥匙串访问，允许就行（如果设置里的权限显示没开，在系统设置里把旧的 WildLinguist 删掉再加一次）。
- 聊天翻译（屏幕识字）支持 Mac 和 Windows。回复助手在 Linux 上也编译运行过。
- 快捷键在设置里能改。如果提示快捷键被占用，换一个就行。

### 隐私和安全

- **API key 存在系统钥匙串里**，不写进任何文件，只发给你选的那家服务商。伴侣程序不连任何别的服务器。开发时也可以用环境变量 `WILDLINGUIST_API_KEY` 提供 key。
- **发给 AI 的只有两样**：框选区域里识别出的聊天文字（连同前几句做上下文），和你在回复助手里输入的话。截图本身不发出去，识字在本机用系统自带的功能完成（Mac 的 Vision，Windows 的文字识别）。「词典辅助」挡位不读聊天，查词只在本机查，什么也不发。
- **不碰游戏**：不读游戏内存，不读游戏文件，不往游戏里发按键，不替你发言。它截屏用的是系统给截图和录屏软件用的接口（Mac 的 ScreenCaptureKit，Windows 的 GDI），而且只截你框的那块。
- 设置存在 `settings.json`，用量统计存在 `usage.json`（只有数字），都在 Mac 的 `~/Library/Application Support/app.wildlinguist.companion/` 或 Windows 的 `%APPDATA%\app.wildlinguist.companion\` 里，里面没有 key。

## 补充黑话词典

词典在 [glossary/slang.txt](glossary/slang.txt)，一行一条，文件开头写了格式。漏了词、解释不对，直接改这个文件，然后运行 `python3 tools/build_glossary.py` 重新生成插件数据，一起提交。

## 开发

- 数据：`python3 tools/build_data.py` 从 [wago.tools](https://wago.tools) 下载无限最新版本的游戏数据表（无限缺的老物品名用怀旧服的补），再下载固定版本的 pfQuest NPC 表，重新生成 `addon/WildLinguist/Data/*.lua`（物品、法术、地区、NPC，以及聊天里认名字用的 `Mentions.lua`）。游戏更新后跑一次再提交。
- 黑话：`python3 tools/build_glossary.py` 把 `glossary/slang.txt` 生成 `addon/WildLinguist/Data/Slang.lua`。
- 伴侣程序的对照表：`python3 tools/build_companion_data.py` 从插件数据生成 `companion/src-tauri/data/names.tsv`（编进程序里）。改了插件数据后跑一次。黑话直接读 `glossary/slang.txt`，不用另外生成。
- 伴侣程序查词用的通用词典：`python3 tools/build_dictionary.py` 下载 ECDICT（约 66 MB，也可以用 `--input` 指定已经下好的 `ecdict.csv`），挑出常用词，去掉医学、化学、计算机之类的专业释义，生成 `companion/src-tauri/data/dictionary.tsv`（约 2 MB，编进程序里）。
- 测试：`lua5.1 tests/run.lua`。测试用 `tests/wow_stubs.lua` 模拟游戏接口，载入真实数据跑，也会检查黑话数据和伴侣程序的对照表是不是最新的。
- 伴侣程序：`cd companion/src-tauri && cargo test` 跑测试，`cargo tauri dev` 带界面运行。Rust 代码在 `src/`，界面是 `companion/ui/` 里的纯 HTML/JS，不用 Node。Mac 专用的截屏和识字在 `src/capture/macos.rs`。

## 许可证

代码使用 [MIT 许可证](LICENSE)。`addon/WildLinguist/Data/` 和 `companion/src-tauri/data/` 里的物品、法术、NPC、地区名是暴雪的游戏数据，版权归暴雪娱乐所有，不在 MIT 许可范围内。NPC 列表整理自 pfQuest（MIT 许可，© 2017-2021 Eric Mauser (Shagu)），许可全文在 `addon/WildLinguist/Data/Npcs.lua` 开头。伴侣程序查词用的通用词典 `companion/src-tauri/data/dictionary.tsv` 取自 [ECDICT](https://github.com/skywind3000/ECDICT)（MIT 许可，© 2025 Linwei），许可全文在这个文件开头。
