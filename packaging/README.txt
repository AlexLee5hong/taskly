Taskly — 本地优先的桌面任务管理工具
========================================

系统要求
--------
- Windows 10 / 11（x64）
- 不需要安装 .NET、WebView2 或其他运行库


两种版本
--------
【绿色版（免安装）】
1. 将 Taskly-*-windows-x64-portable.zip 完整解压到任意文件夹（不要在压缩包内直接运行）。
2. 双击文件夹里的 Taskly.exe 即可使用，无需管理员权限。
3. 需要开机自启时，在应用内的「设置」中开启即可。

【安装版】
1. 运行 Taskly-*-windows-x64-setup.exe，按向导完成安装。
2. 默认安装到当前用户目录（%LOCALAPPDATA%\Programs\Taskly），无需管理员权限。
3. 安装程序会创建开始菜单快捷方式，并可勾选创建桌面快捷方式。
4. 可在「Windows 设置 → 应用 → 已安装的应用」或开始菜单的「卸载 Taskly」中卸载。
5. 卸载只移除程序文件，不会删除你的任务数据。


数据位置（两个版本共用）
------------------------
- 数据文件：%LOCALAPPDATA%\Taskly\taskly.json
- 单实例锁：%LOCALAPPDATA%\Taskly\taskly.lock

任务、设置、番茄专注记录都在 taskly.json 中。绿色版和安装版读取同一份本地数据，
因此可以在不丢失任务的情况下从绿色版切换到安装版（或反过来）。
备份时请先退出 Taskly，再复制 taskly.json。


首次运行提示
------------
- 本发行版未进行商业代码签名，Windows SmartScreen 可能提示「Windows 已保护你的电脑」。
  确认文件来自本仓库的 GitHub Releases 后，点击「更多信息」→「仍要运行」即可。
- 建议使用 SHA256SUMS.txt 核对下载文件的 SHA-256。
- 首次运行会使用系统自带中文字体；如界面文字显示异常，请确认 C:\Windows\Fonts 下存在
  msyh.ttc、simhei.ttf 或 simsun.ttc。
