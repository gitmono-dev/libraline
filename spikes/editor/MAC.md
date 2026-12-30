# LL-03 · macOS 原型复验

本包只验证编辑器可接入性。使用临时目录，窗口直接打开 LL-01 千块样本的内存副本。第四行带一个只读引用，自定义节点从载荷取目标并查询固定的 Q 示例。没有工作区服务，退出不会自动保存。

## 构建与回滚

Apple M4 Max、128 GB、macOS 27.2.1，Rust 1.101.0，完整 Xcode 与 Metal 工具。沿用 LL-02 的 gpui-rich，打开 gpui 功能，gpui-kit 0.10.0、gpui-pre 0.3.12。原生时间戳和剪贴板通过 objc2 调用。版本及传递依赖由实验目录的 Cargo.lock 固定。

在本目录执行以下命令。脚本输出本次独立安装的 .app 路径。双击或使用 Finder 前往该路径打开。调试版仅本机临时签名，不做分发。

```sh
export DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
cargo fmt --check
cargo test --locked
cargo test --features gui --locked
cargo clippy --locked --all-targets --features gui -- -D warnings
./package-mac.sh
```

⌘S 仅写包旁的 probe.json 和 state.json，前者为 gpui-rich 调试快照，包含内部节点号，仅供同版本重挂载对比。后者记录修订、选区、预编辑拒绝计数、输入源和引用展开状态。⌘Q 退出，重新打开同一路径即读取快照。禁止把上述文件当作产品数据或导入用户目录。结束后删除该次 mktemp 创建的 ll03.* 目录及其内容。平台缺测按 ADR-01 处理。

## 逐项复验

1. 按 [MEASURE](MEASURE.md) 使用全新安装，首行末尾按 ⌘⌥P，再逐键输入指定序列。每次等待帧绘制。完成后复核标题 r101、异常 false，times.json 与 result.txt。首个有效包打开 323 ms，p95 25.389 ms。中间包打开 293 ms，p95 23.492 ms。最终包从 main 到首屏后下一帧 633 ms，100 个按键对应 r1 至 r101，p95 18.562 ms，异常 false。[原始微秒序列](evidence/mac-us.json)按时间排列，可用 `python3 -c 'import json; t=json.load(open("evidence/mac-us.json")); assert len(t)==100; print(sorted(t)[94])'` 复算。前两次为分批输入。最终包经用户授权用 CGEvent 向前台原型发 ABC 键，按下约 18 ms，释放后约 128 ms 至下一键。未测满负荷连发。
2. 用方向键到第三行，Home、Shift+↓、Shift+End、⌘S。检查选择端点在不同块。首轮误选首块的两个视觉行，作废。重测锚点为 3 的字节 0，焦点为 4 的字节 32。⌘C 后在第五行末按 ⌘V，⌘Z 和 ⇧⌘Z，核对两个段落及样式。最终包从 1000 到 1002 块，新增 gpui-rich 临时节点 1001、1002，载荷保持原目标。不要用纯文本粘贴替代。
3. 在第六行 Tab，⌘⌥↓ 或 ⌘⌥↑ 移动当前行。实测 5、6、7 变成 5、7、6，撤销恢复再重做，6 的缩进为 1，输入 x 落在 6。该探针只测试单行移动。产品的整棵子树移动由 LL-04、05 实现。⌘⌥R 展开或收起引用。滚轮经过 497 附近至末屏 983 起，展开再输入 y，光标仍在此前编辑的 8。保存重开再存，解析两份 JSON 全量比对相等，保留树、层级、链接与目标，键序无需一致。
4. 第三行 End、Shift+Home，再按 ⌘B、⌘I、⌘⌥H、⇧⌘X。移至行尾左移三个字素并回车，实测“中文”和“🧭格式”两侧都有 weight 700、斜体、高亮和删除线。退格、⌘⌥1 切标题，逐步撤销重做并核对选区。完整菜单、快捷键冲突与跨栏由 LL-05 系列验收。
5. 外部 HTML 用加粗、斜体和链接样本，检查保存后的 spans。默认路径仅取 GPUI 元数据，本机自动粘贴只观察到文字。在捕获按键阶段读取 public.html 仍未生效，改为捕获 GPUI Paste 动作并发送 PasteHtml。曾有一次自动粘贴取到非样本内容，立即撤销，未纳入证据。前台实测最终包显示 HTML · public.html。第二行保存内容依次包含 weight 700、italic true 和链接 https://example.invalid/n。独立 tests/html.rs 验证相同 HTML 进入库的 ClipboardFragment 后得到三个正确样式与 href。外部 HTML 安全过滤、数据上限和产品菜单由 LL-05b 验收。图片、公式原子载荷见 LL-02，LL-05b 才接入实际资源和导入限制。
6. 聚焦首行末尾，切换中文拼音。逐键输入 nihao，观察候选区、正文修订、IME 计数和 UTF-16 标记区间。在有标记文本的通知中向同一视图提交旧修订插入 STALE，必须在分发前拒绝。程序断言标记区间及选区未变。选择“你好”，⌘S 后核对只增一笔，⌘Z 回到原文，⇧⌘Z 恢复一次。

## 选型结论

采用 GPUI Kit + gpui-rich 进入 LL-04。在上述 macOS 原型范围内没有重写输入法、选区和历史内核。LL-04 由业务核心持有跨栏共享事务，LL-05 需要避免两栏重复记账或局部历史分叉。Windows 和 Linux 未测，按最新要求不在第一阶段验收范围。

首轮按应用定向发送字母只到 ABC，未作为中文证据。最终包另起干净实例，首行末尾，按用户许可仅在进程和前台包名均匹配时用 CGEvent 发键，TIS 确认微信输入法 com.tencent.inputmethod.wetype.pinyin。GPUI 返回的 U.S. 是键盘布局，不能代替输入源证明。输入 nihao 时标题 r1、IME 11、标记 12..18，正文不变。空格后 r2，累计 19 次拒绝（通知数，非字数），首行仅追加“你好”。撤销 r3 恢复原文，重做 r4 恢复“你好”。光标 UTF-8 偏移 22 → 28 → 22 → 28。测试后 TIS 已回到 ABC。详见[脱敏记录](evidence/checks.json)。
