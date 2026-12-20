## 下载哪个

- **Windows 10 / 11**：下载 `WildLinguist_…_x64-setup.exe`，双击安装。不用管理员权限。
- **Mac（macOS 14 或更新，Apple 芯片和 Intel 都行）**：下载 `WildLinguist_…_universal.dmg`，打开后把 WildLinguist 拖进「应用程序」。

游戏内插件不在这里，照 README 里「安装插件」那节装。

## 第一次打开会被系统拦一下

安装包没有花钱买的开发者签名，所以：

- **Windows** 会弹「Windows 已保护你的电脑」：点「更多信息」→「仍要运行」。
  - 如果提示的是「智能应用控制已阻止」，没有「仍要运行」按钮：这是 Windows 11 的「智能应用控制」，只能在「设置 → 隐私和安全性 → Windows 安全中心 → 应用和浏览器控制 → 智能应用控制设置」里关掉它才能装，详见 README 的常见问题。我们正在申请代码签名，拿到后就不会再被拦。
- **Mac** 会说无法打开或无法验证开发者：先点「完成」关掉提示，然后去「系统设置 → 隐私与安全性」，往下翻到安全性那里，点 WildLinguist 旁边的「仍要打开」，输入开机密码确认。只有第一次需要。

## Code signing policy / 代码签名政策

安装包怎么签名、伴侣程序会把什么数据发给谁，见 [代码签名政策](https://github.com/Antonidasw/WildLinguist/blob/HEAD/CODE_SIGNING_POLICY.md)。
