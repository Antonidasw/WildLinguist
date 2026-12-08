# WildLinguist

给在美服玩《魔兽世界：无限》（WoW: Forever）的中文玩家用的插件。客户端用简体中文，插件补上官方英文名，这样就能跟英文玩家说同一个名字。

现在是 v0.5，只有插件部分，不用 AI，也不用配 API key。后面要做的伴侣程序（聊天翻译、回复助手）见 [docs/research.md](docs/research.md)。

## 功能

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

## 安装

1. 把 `addon/WildLinguist` 整个文件夹复制到无限的插件目录：
   - Mac：`/Applications/World of Warcraft/_forever_/Interface/AddOns/`
   - Windows：`World of Warcraft\_forever_\Interface\AddOns\`

   找不到的话，在战网里选《魔兽世界：无限》，点齿轮 →「在访达中显示」（Windows 是「在资源管理器中显示」）。
   复制完应该是 `AddOns/WildLinguist/WildLinguist.toc`，不要多套一层文件夹。
2. 完全退出游戏再进（新装的插件 `/reload` 不一定认）。
3. 在角色选择界面左下角的「插件」里确认 WildLinguist 已勾选。如果显示「过期」，勾选「加载过期插件」。

## 命令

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

## 安全

插件只用暴雪提供给插件的正常接口：改鼠标提示用 TooltipDataProcessor，改发出的文字用聊天框发送前给插件留的事件 `ChatFrame.OnEditBoxPreSendText`，拾取窗口和掷骰框只是在暴雪的框上加一行字。不读写游戏内存，不自动发消息，不替你点任何按钮。

## 补充黑话词典

词典在 [glossary/slang.txt](glossary/slang.txt)，一行一条，文件开头写了格式。漏了词、解释不对，直接改这个文件，然后运行 `python3 tools/build_glossary.py` 重新生成插件数据，一起提交。

## 开发

- 数据：`python3 tools/build_data.py` 从 [wago.tools](https://wago.tools) 下载无限最新版本的游戏数据表，再下载固定版本的 pfQuest NPC 表，重新生成 `addon/WildLinguist/Data/*.lua`（物品、法术、地区、NPC，以及聊天里认名字用的 `Mentions.lua`）。游戏更新后跑一次再提交。
- 黑话：`python3 tools/build_glossary.py` 把 `glossary/slang.txt` 生成 `addon/WildLinguist/Data/Slang.lua`。
- 测试：`lua5.1 tests/run.lua`。测试用 `tests/wow_stubs.lua` 模拟游戏接口，载入真实数据跑，也会检查黑话数据是不是最新的。

## 许可证

代码使用 [MIT 许可证](LICENSE)。`addon/WildLinguist/Data/` 里的物品、法术、NPC、地区名是暴雪的游戏数据，版权归暴雪娱乐所有，不在 MIT 许可范围内。NPC 列表整理自 pfQuest（MIT 许可，© 2017-2021 Eric Mauser (Shagu)），许可全文在 `addon/WildLinguist/Data/Npcs.lua` 开头。
