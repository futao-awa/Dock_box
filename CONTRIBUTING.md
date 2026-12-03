# 贡献指南

新版的维护入口为 Cargo.toml 与 desktop/。需要 Windows x64、Rust MSVC、C++ Build Tools 和 Windows SDK；不需要安装 Node.js 或 .NET。

    git switch -c fix/your-change
    .\scripts\rust.ps1 run --locked

较大改动请先说明实际问题。新增配置要同步默认值、校验、迁移、UI 和测试；保持旧配置与分类入口兼容。所有 Win32/GDI/COM 资源明确归属并在退出释放。窗口过程不借用 App 状态，阻塞调用不进入输入钩子线程。中文路径、快捷方式参数、DPI 和窗口层级是支持场景。

提交前执行 Rust 格式检查、相关单元测试与 Release 构建；窗口/启动改动增加隔离原生回归，界面改动提供真实画布截图。详见 TESTING.md。Electron/React/C# 1.x 已停止维护，请到 [归档分支 `archive/electron-1.x`](https://github.com/futao-awa/Dock_box/tree/archive/electron-1.x) 查阅旧版源码与命令。

提交格式为 type(scope): 中文简述。先检查 git status、git diff，选择性暂存；不提交缓存、target、安装包、日志、密钥或本机配置。推送和发布由维护者明确授权。便携产物必须记录源码 commit、dirty 状态、完整源码快照、构建命令、时间、SHA-256 和验证结果。
