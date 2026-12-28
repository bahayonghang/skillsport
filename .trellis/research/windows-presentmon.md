# Windows 本机帧呈现采样（PresentMon）

## 当前结论

- 2026-12-28 用户确认本机已安装 Intel PresentMon；本机核实版本为 2.6.1，控制台为 `C:\Program Files\Intel\PresentMon\PresentMonConsoleApplication\PresentMon-2.6.1-x64.exe`。不在当前 PATH；不要误用 `PresentMonApplication` 下的图形程序，也不要仅因 `which` 没有命中就判定未安装。
- 仅适用于本机。按[Windows 验证指南](../../docs/agents/build-and-test.md)给 `windows_check.py --presentmon` 或 `measure-presentmon.ps1 -PresentMonPath` 传入带引号的完整路径。升级后在同一控制台目录查实际版本，使用 `--help` 查看版本和选项。ETW 权限与是否安装分开判断；必须有目标进程的有效呈现记录才能判定静置帧数。
