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
- **No telemetry.** The app has no analytics, crash reporting, update checks or any other network traffic of its own.
- **Local data.** Settings and usage counters are stored on the user's computer. The API key is stored in the operating system's credential store (Windows Credential Manager / macOS Keychain).
- **Installer.** If Microsoft Edge WebView2 Runtime is missing, the Windows installer downloads and installs it from Microsoft. Windows 11 already includes it.
- **Uninstall.** The app is removed in Windows "Settings → Apps" like any other program.

隐私方面：只有你开始翻译或用回复助手时，伴侣程序才会把**文字**发给**你在设置里选的那家 AI 服务**，用的是**你自己的 API key**。发的是从你框选区域里认出的聊天文字，或你自己输入的文字，不发截图，识字在你电脑上完成。查词用的是程序自带的词典，不联网。没有统计、没有崩溃上报、不检查更新，除此之外不联网。设置和用量存在你自己电脑上，API key 存在系统的凭据管理器或钥匙串里。电脑缺 WebView2 时，安装程序会从微软下载安装。卸载在「设置 → 应用」里。
