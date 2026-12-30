# LL-11 · 交接基线和本地客户端探针

2026-12-30 UTC，在 macOS 27.2.1 arm64、Homebrew Python 3.15.3 上，从计划提交 `b3aef4546baa129e96534f5b840828e1e6db8b3e6fe4c46828db2f36c8561ad1` 起执行。见[试验步骤与评分](../tests/fixtures/handoff/README.md)。S 第 1 版的 SHA256SUMS 摘要为 `74fcefd6a3167ab9a31a9bb077accb2973af48c21bed0025f5863a515e1f9e16`。样本和参考答案仅供合成试验。

## 已实测

从仓库根运行以下命令。脚本只调用本机程序，在私有临时目录中生成两套互不相通的临时配置。sandbox-exec 拒绝外网、用户 HOME、源码目录及对端目录访问。观察到 Codex 预连接 WebSocket 失败及临时路径别名警告，均未影响本地协议。客户端不发起模型回合。

```sh
(cd tests/fixtures/handoff && shasum -a 256 -c SHA256SUMS)
python3 -I tests/fixtures/handoff/probe.py
```

- 两个独立的 Codex CLI 0.180.0 app-server 实例各启一个临时只读 thread，禁审批、无账号。用本机生成的 app-server 类型确认 initialize、thread/start、mcpServerStatus/list 与 mcpServer/tool/call 参数。实际 stdio 初始化投影均为 `{"protocolVersion":"2025-06-18","clientInfo":{"name":"codex-mcp-client","version":"0.180.0"}}`。宿主用内置 MCP client，探针以 Python 标准库实现受限消息，不依赖外部 SDK。LL-16 先按此版本和 JSON-RPC 换行帧对接。
- 可行的宿主界面为用户在可信终端主动运行的伴随程序。每套独立目录仅本用户可进，宿主先建私有 Unix 监听端，再由客户端按临时配置启动桥，桥连桌面取得随机码并回传该宿主专用端。探针以两个本地监听端模拟桌面和伴随程序。桌面核对且人确认后才返回 MCP 初始化结果，超时或拒绝应关闭连接。生产时桌面只显示桌面一侧，宿主只显示自己一侧；独立验证显示码不是访问凭证。模型不参加确认，不通过工具参数、环境变量或持久配置传码。保持进程及端点隔离，禁用模型的文件与命令工具。缺独立可信界面即停用。
- 自动运行输出 A/B 两条握手及 PASS。验证缺码、错配、60 秒边界（注入时钟）和重放均拒绝，正确匹配只放行一次。每个线程只能列出 empty_probe，实际调用仅返回 empty。另用私密伪终端自动核对 manual 模式两对显示值并确认，退出 0。没有真人参与。关闭宿主 stdin 后桥的桌面连接到达 EOF，临时配置摘要前后一致，临时 HOME 随测试删除。用户 Codex 和 agy 的 MCP 配置摘要前后相同，未保留原配置或显示码。
- agy 1.6.6 在临时 HOME 下用 mcp add/list 登记空命令并可见 enabled。没有独立配对或实际调用证据，不作为本卡通过的客户端。双审继续使用本机 agy 的 Gemini Neon High。

## 留待实测

探针仅证明两个真实客户端实例的连接与模型外核对路径可行。LL-16 以实际桥替换探针，验收取消、断线、拒绝及身份绑定。LL-22 仍须主动调用两路真实 Agent 和全新接手会话，按封存顺序比较；本卡不声称实际交接收益，也未向第三方上传样本。回滚时退出临时宿主并移除临时目录，确认工作区、用户配置与启动前相同。

## 修订记录

首轮清单 e82314f43c389efa2b8d2ddfa83243f4e216d774f22ace7c00cb7f98d64ee6aa。Gemini Neon High PASS，隔离 Codex FAIL。补入三种仅替换 PB 的输入、保持 B 修订不变的真值、A 侧逐字段响应核对和独立新会话评分，重新封存样本及试验步骤。
