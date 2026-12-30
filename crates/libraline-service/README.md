# NoteService

LL-13 提供桌面进程内的本地所有者入口。LL-14 起桌面通过此入口创建或打开 schema 2 工作区，旧库使用 upgrade，JSON 使用 restore_backup，均需另选空目录。调用 prepare 冻结当前会话与图片，将同一个请求交给 submit，按回执确认对应版本。当前编辑可在等待时继续。超时只查证原请求，不能生成另一个操作重试。历史查询使用固定事务序号。此接口提供完整工作区，不能交给 Agent 或作为 MCP 的响应。仅锁持有者可以恢复写入。运行 `cargo test --locked --offline -p libraline-service`。
