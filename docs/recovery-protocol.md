# 系统光标备份与崩溃恢复协议

1. **单实例互斥**：`cursor-app` 启动时获取命名 `Mutex`，防止多进程互抢系统光标。
2. **遗留备份检查**：在替换任何光标前，若 `%LOCALAPPDATA%\FilideFluctusCursor\cursor-scheme-backup.json` 已存在且所属会话已失效，先执行还原。
3. **启动守护进程**：拉起 `cursor-guard --pid <main_pid> --session <uuid> --backup <path>`，确认就绪后再调用 `SetSystemCursor`。
4. **正常退出**：`cursor-app` 通过 RAII `Drop` 还原系统光标、清理备份文件并通知 `cursor-guard` 正常退出。
5. **异常终止**：`cursor-guard` 等待主进程句柄信号后，校验 `session` 一致再执行还原并清理备份。
