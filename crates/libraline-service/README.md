# NoteService

LL-13 提供桌面进程内的本地所有者入口。仅显式创建或打开 schema 2 测试库，桌面切换留待 LL-14。调用 prepare 冻结当前会话与图片，将同一个请求交给 submit，按回执确认对应版本。当前编辑可在等待时继续。超时只查证原请求，不能生成另一个操作重试。历史查询使用固定事务序号。此接口提供完整工作区，不能交给 Agent 或作为 MCP 的响应。仅锁持有者可以恢复写入。运行 `cargo test --locked --offline -p libraline-service`。
