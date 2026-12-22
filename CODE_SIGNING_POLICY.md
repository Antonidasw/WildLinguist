# Code signing policy / 代码签名政策

> **Status:** application to SignPath Foundation pending. Releases up to and including v0.1.0 are **not signed**.
>
> **状态：** 正在向 SignPath Foundation 申请。v0.1.0 及以前的版本**没有签名**。

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org)

## What gets signed / 签什么

Only the Windows build of the WildLinguist companion app, produced from this repository by the [`Installers` GitHub Actions workflow](.github/workflows/release.yml) when a version tag (`v*`) is pushed:

- `wildlinguist-companion.exe`: the app itself
- `WildLinguist_<version>_x64-setup.exe`: the NSIS installer, and the uninstaller it creates

Nothing is signed by hand or on a developer's own machine. Every signing request is a build from a tagged commit in this repository, and each one is approved manually by an approver (see below).

The in-game addon (`addon/`) is Lua source that the game loads directly. It contains no binaries and is not signed.

只签 WildLinguist 伴侣程序的 Windows 版本。安装包由本仓库的 GitHub Actions 打包流程在推版本标签时自动编译，签名前要经过审批人逐次手动批准。不在任何人自己的电脑上手动签名。游戏插件是 Lua 源码，不签名。

## Team roles / 团队分工

The project currently has a single maintainer, who holds all three roles.

| Role | Who |
|---|---|
| Committers and reviewers | [Antonidasw](https://github.com/Antonidasw) |
| Approvers | [Antonidasw](https://github.com/Antonidasw) |

Changes from anyone outside the team arrive as pull requests and are reviewed by a team member before merging. All team members use multi-factor authentication for GitHub and SignPath.

## Privacy policy / 隐私说明

This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it.

In detail:

- **AI translation.** When the user starts translation or uses the reply assistant, the companion sends **text** to the AI provider **the user picked in Settings**, using **the user's own API key**. The text is the chat lines read from the screen region the user selected, or the text the user typed. Supported providers include Anthropic, OpenAI, DeepSeek, Google Gemini, Alibaba Qwen, Moonshot, Zhipu and OpenRouter, or any address the user enters. Each provider's own privacy policy applies to what it receives. Word lookup uses a dictionary built into the app and sends nothing. No screenshots or images are sent: text recognition happens locally, using the operating system's own OCR.
- **Ask the companion (guides and advice).** When the user asks a question, the companion sends **text** to the same AI provider, with the same key: the question and the earlier questions and answers of that talk, the character details the user filled in (level, race, class and a free note), matching entries of the game data built into the app, and, while chat translation is running, the last few chat lines. If the user clicked "看屏幕" (read the screen), the text recognised once on the whole monitor the game is on is sent with the next question; the app shows that text first and the user can remove it. The app never reads the whole screen on its own. The recommendations by level, race and class are made on the user's computer and send nothing.
- **Warcraft Wiki.** Off by default. Once the user turns it on, in Settings or with the button "去 Warcraft Wiki 查一下" (look it up on Warcraft Wiki) under an answer, the companion may look up a name that its own data lacks on warcraft.wiki.gg while answering a question. Only the name being looked up is sent, not the question. It can be turned off again in Settings. That site's own privacy policy applies.
- **No telemetry.** The app has no analytics, crash reporting, update checks or any other network traffic of its own.
- **Local data.** Settings and usage counters are stored on the user's computer. The API key is stored in the operating system's credential store (Windows Credential Manager / macOS Keychain).
- **Installer.** If Microsoft Edge WebView2 Runtime is missing, the Windows installer downloads and installs it from Microsoft. Windows 11 already includes it.
- **Uninstall.** The app is removed in Windows "Settings → Apps" like any other program.

隐私方面：只有你开始翻译或用回复助手时，伴侣程序才会把**文字**发给**你在设置里选的那家 AI 服务**，用的是**你自己的 API key**。发的是从你框选区域里认出的聊天文字，或你自己输入的文字，不发截图，识字在你电脑上完成。查词用的是程序自带的词典，不联网。

问伴侣（攻略和建议）：你提问时，发给同一家 AI 服务的是你的问题和这次聊过的内容、你填的角色情况（等级、种族、职业和备注）、程序自带资料里查到的条目；正在翻译聊天的话，还有最近几句聊天。只有你点了「看屏幕」，才会识别一次游戏所在的整块屏幕，认出来的文字跟着下一个问题发出去；发之前会给你看，可以去掉。程序不会自己去读整个屏幕。按等级、种族、职业给的推荐在你电脑上算，什么都不发。

去 Warcraft Wiki 查：默认关着。你在设置里打开，或者点了答案下面的「去 Warcraft Wiki 查一下」以后，回答问题时自带资料里没有的名字会去 warcraft.wiki.gg 查，只发要查的名字，不发你的问题，随时能在设置里关掉。

没有统计、没有崩溃上报、不检查更新，除此之外不联网。设置和用量存在你自己电脑上，API key 存在系统的凭据管理器或钥匙串里。电脑缺 WebView2 时，安装程序会从微软下载安装。卸载在「设置 → 应用」里。
