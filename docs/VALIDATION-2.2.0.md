# 2.2.0 本地交付验证记录

日期：2026-12-03（Asia/Shanghai）。源码基线：`f21de7a34f98e349c29e04d0d652407832377035`，分支 `refactor/native-desktop`，工作区包含未提交的原生重构。交付目录的完整源码 ZIP 保存本次工作区源码；`build-info.json` 记录源码快照、EXE 的 SHA-256、工具链、构建与打包时间。未提交或推送 Git，也未发布 GitHub Release。

## 构建与最终文件

- 产品：dock_box 2.2.0，native-x64，本地便携版。
- 宿主：Windows 10，build 19045；编译器：Rust 1.85.1，MSVC，目标 `x86_64-pc-windows-msvc`。
- 构建命令：`scripts/rust.ps1 -CargoArgs @('build','--release','--locked','--target-dir','target/v220')`。
- 被测文件：`target/v220/release/dock_box.exe`，1,262,080 字节。
- 最终 EXE SHA-256：`F9676AE3ABA3E485FABFFEB206BBF7D8919B4F9C1379F40FD8A6AFC64C16291F`。
- 运行时为 Rust / Win32 / GDI+；不需要 Electron、WebView、Node.js 或 .NET。

## 验证结果

- 格式检查通过：`scripts/rust.ps1 -CargoArgs @('fmt','--all','--','--check')`。
- `git diff --check` 通过。
- Rust 单元测试 44 通过、0 失败：`scripts/rust.ps1 -CargoArgs @('test','--locked','--target-dir','target/v220')`。原始输出为 `artifacts/rust-review-v220/tests-final.txt`。
- Release 构建通过；之后未再修改 Rust 源码。
- 最终 EXE 原生窗口回归通过：`scripts/smoke-rust.ps1 -Exe target/v220/release/dock_box.exe -Output artifacts/rust-review-v220/smoke-delivery`。
- 最终 EXE 联网复测通过：`scripts/probe-network.ps1 -Exe target/v220/release/dock_box.exe -Output artifacts/rust-review-v220/network-delivery-retry`。

窗口回归覆盖真实窗口消息与 Shell 启动、中文参数和工作目录、快捷方式、图形化编辑保存/取消、拖动排序与分类折叠、80 次分类展开/关闭/外部点击、圆角透明窗口、波浪与页面动画定时器结束、四张内置壁纸、损坏背景回退和解码尺寸上限、右键菜单点击/Esc/外部关闭、开源页、更新提醒和忽略版本重启持久化、禁止联网及过期结果拦截。还验证了“已是最新版本”提示在保存后保留、倒影不扩大底板、遮挡窗口下不悬停唤起、三种层级及 Core Audio 读取。未更改系统音量。

最终空闲采样 5.0013956 秒：进程 CPU 时间 0.03125 秒，折算单核占用约 0.62%；重绘 0 次、WM_PAINT 0 次；工作集 37,785,600 字节（36.04 MiB），提交量 8,880,128 字节（8.47 MiB）；GDI 对象 52 → 52；采样窗口数 1，Dock 非置顶。采样使用独立默认配置，关闭面板和弹出组件，输入钩子保留、物理输入转发暂停。短时间采样不能代表所有机器和使用场景。

## 联网验证与离线行为

最终文件首次联网验证中 GitHub 成功，壁纸返回 Windows 错误 12029（连接失败），记录保留于 `artifacts/rust-review-v220/network-delivery/network-report.json`。随后对同一 EXE 复测，两项均成功：

- GitHub 正式发布版本读取为 `1.0.0`，低于本地 `2.2.0`，因此不应弹出新版提醒。本地版本尚未发布至 GitHub。
- 随机壁纸下载 412,753 字节，缓存解码尺寸 849 × 600。
- 禁止联网同时拦截更新和壁纸；进行中的请求关闭耗时为本次计时的 0 毫秒，工作线程以错误返回。

联网记录反映本机当次服务与代理状态，不保证外部服务持续可达。失败时保留缓存或使用内置背景。测试未更改日常配置、任务栏、桌面图标、自启或系统音量。禁止联网针对本软件的请求及对应网络入口，不创建防火墙规则，也不限制经 Dock 启动的其他程序。

## 视觉与实机边界

七个页面、滚动状态、四种分类布局及动画帧的原生画布快照位于 `artifacts/rust-review-v220/snapshots-final`；最终 EXE 的主题、开源页、右键菜单和更新窗口截图位于 `artifacts/rust-review-v220/smoke-delivery`。更新窗口截图中的 v9.0.0 为合成测试数据。

回归驱动真实窗口消息，仍需实际鼠标、多屏混合 DPI、Windows 11 任务栏、登录自启及第三方桌面工具共存的目标机验收。任务栏材质效果会随 Windows 版本变化。内嵌壁纸的使用边界见 `desktop/assets/README.md`。
