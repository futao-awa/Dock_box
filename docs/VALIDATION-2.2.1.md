# 2.2.1 本地交付验证记录

日期：2026-12-03（Asia/Shanghai）。源码基线 `f21de7a34f98e349c29e04d0d652407832377035`，分支 `refactor/native-desktop`，工作区包含未提交的原生重构。交付目录中的源码 ZIP 保存本次完整源码，`build-info.json` 记录源代码、EXE 哈希、工具链和构建时间。本次未提交或推送，也未发布 GitHub Release。

## 构建与文件

- 版本：dock_box 2.2.1，native-x64，本地便携版。
- 宿主：Windows 10 build 19045；Rust 1.85.1 / MSVC，目标 `x86_64-pc-windows-msvc`。
- 构建：`scripts/rust.ps1 -CargoArgs @('build','--release','--locked','--target-dir','target/v221')`。
- 被测 EXE：`target/v221/release/dock_box.exe`，1,277,440 字节。
- 最终 EXE SHA-256：`099F71D813458C0FAC391FEE6AE7FB5543AF2B2AB05878871EB9485587918504`。
- Rust / Win32 / GDI+ 单进程运行；不需要 Electron、WebView、Node.js 或 .NET。

## 验证

- 格式检查与 `git diff --check` 通过。
- 49 项 Rust 单元测试通过，0 失败；命令 `scripts/rust.ps1 -CargoArgs @('test','--locked','--target-dir','target/v221')`，输出 `artifacts/rust-review-v221/tests-final.txt`。
- Release 构建通过；最终构建后未再修改 Rust 源码。
- 原生窗口回归通过：`scripts/smoke-rust.ps1 -Exe target/v221/release/dock_box.exe -Output artifacts/rust-review-v221/smoke-final`。
- 独立内存测量通过：`scripts/measure-memory.ps1 -Exe target/v221/release/dock_box.exe -Output artifacts/rust-review-v221/memory-final -Config artifacts/rust-review-v221/memory-before/input-config.json`。

新增检查覆盖原色背景像素、旧灰色遮罩停用、模糊核对称性与恒定颜色、预乘 Alpha、不透明度、解码后输入流释放及尺寸限制。真实窗口回归验证背景设置路由、关闭释放与重开恢复、40 项分类和应用管理图标的按需加载及释放。四边紧凑画布与原全屏布局在偏移和波浪状态下保持相同的全局位置和图标大小。

既有回归仍通过：80 次分类开关、外部点击、Esc、拖动/折叠、动画定时器结束、真实 Shell 和快捷方式启动、中文参数/工作目录、编辑保存/取消、倒影底板尺寸、窗口遮挡和层级、更新提醒/忽略持久化、禁止联网与过期结果拦截。音量通过 Core Audio 只读验证并检查白色组件创建/释放，未更改系统音量。

最终完整回归后的空闲采样为 5.0082952 秒，进程 CPU 时间 0 秒，重绘和 WM_PAINT 均为 0，GDI 对象 52 → 52。完整回归预热了编辑器、背景模糊、40 项图标和 Shell 等路径，其总工作集 38,973,440 字节、提交量 10,563,584 字节；此数值不应与下面独立进程的私有工作集混用。

## 新旧版本内存对比

两版使用相同配置：20 个主栏条目（含分类与分隔）、60 个分类条目、72 个自定义图标，图标尺寸 43、缩放 70%。输入配置 SHA-256 为 `A535919492605360D2F6F276AB1E88BB5D9D95BE4F70F4F0C69041E1FC07AE0B`。原始配置仅复制到本地忽略的测试目录，不随交付包分发。

每种背景使用独立进程，先打开控制中心，再关闭、重新打开和再次关闭；关闭后等待 1 秒采样。禁用网络，随机模式使用同一张已有缓存图片。没有调用 EmptyWorkingSet、设置工作集配额或周期性裁剪。数据来自 Windows QueryWorkingSet 的非共享驻留页；提交量和含共享 DLL 的总工作集另记于 JSON。

| 关闭控制中心后的私有工作集 | 2.2.0 | 2.2.1 | 降幅 |
| --- | ---: | ---: | ---: |
| 浅灰背景 | 9.64 MiB | 6.56 MiB | 31.9% |
| 内置背景 | 9.59 MiB | 6.59 MiB | 31.2% |
| 缓存随机背景 | 12.88 MiB | 6.24 MiB | 51.5% |

2.2.1 再次关闭面板后为 6.57 / 6.62 / 6.26 MiB；GDI 对象每次打开为 50、关闭为 48。原始报告：`artifacts/rust-review-v221/memory-before/memory-report.json` 与 `artifacts/rust-review-v221/memory-final/memory-report.json`。旧版 EXE SHA-256 为 `F9676AE3ABA3E485FABFFEB206BBF7D8919B4F9C1379F40FD8A6AFC64C16291F`，新版报告哈希与上述交付 EXE 一致。

该对比是同配置的受控缓存场景，不是联网后或所有机器的占用承诺。HTTPS、系统组件、DPI、入口数量和历史操作会影响实际结果；当前未达到或保证 4 MB。测试不修改用户日常配置，不退出用户正在运行的版本，也不修改其桌面、任务栏、自启或音量。网络传输模块本轮未更改；壁纸本次通过实际缓存图片及内置 JPEG 解码路径验证，前版的在线服务联调结果见 `VALIDATION-2.2.0.md`。

## 视觉与实机边界

`artifacts/rust-review-v221/smoke-final` 包含白色音量组件、原色背景、模糊背景、开源介绍和动效截图；截图已检查。白色音量组件为 76 × 208 逻辑像素，保留拖动、滚轮和静音逻辑。背景默认 100% 不透明、0 模糊，旧版 78% 遮罩不再应用；配置升级前自动备份。

自动回归驱动真实窗口消息，仍需实际鼠标、多屏混合 DPI、Windows 11 任务栏与第三方桌面软件共存的目标机验收。
