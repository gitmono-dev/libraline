# LL-02 · 无窗口编辑器验证

独立实验工作区。输入取自 [LL-01](../../tests/fixtures/work-note/README.md)，目录位置影响编译时的样本路径。无需创建 Libra 仓库、设置账号或运行窗口服务。

## 重跑

在仓库根运行。首次运行需能访问 crates.io，后续可在任意临时副本用 `--offline` 重跑。清空测试产物时仅移除该临时副本。

```sh
cd spikes/editor
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo tree --locked --depth 1
```

macOS arm64，rustc 和 cargo 1.101.0。独立 Cargo.lock 固定 [gpui-rich 0.1.0-pre.3](https://crates.io/crates/gpui-rich/0.1.0-pre.3) 的 crates.io 源与校验和。发布包标明 Apache-2.0 OR MIT，源码版本记录为 `1e1c44b6ddc513fa5f629d14cf5dcb75305565bc`。关闭默认功能，仅使用纯 Rust 模型、SourceBuffer 和 MockShaper。实际 GUI 与 gpui-kit 的组合留给 LL-03。

## 观察与限制

- `megaui_vectors` 按 MegaUI 的 64 字符表映射 12 字节，重放格式正反例。测试别名的固定值不来自运行时分配器。碰撞重试和事务唯一性属于 LL-04、06。
- `two_notes_survive_reparent_delete_history_and_remount` 把 A 的两层树投影为容器和文本，B 仅解析 L 的目标。每步核对真实树、光标、修订、跳转和同名命中。跨父块移动用同一事务的移除和插入。标题和父级变更不产生新的 Q。旧修订在构建事务前拒绝；删除后使用库的历史栈。首轮发现 U 是容器，无法直接取文本光标，改为定位其首个文本子节点。重挂载故意偏移内部 ID，序列化只携带稳定 ID、文案、树、标题、目标和修订。不是完整的存储实现。
- `style_split_graphemes_atoms_and_headless_layout` 检查字素与字节间隙、组合样式、软换行、公式、图片、引用、原始代码和 UTF-16 偏移。模拟排版只验换行和光标矩形。内部 Document 的 JSON 往返只测库的编解码，不作为业务格式。真实字形、公式绘制、图片解码、HTML 导入与系统 IME 还需实机验证。
- `byte_range_preserves_markdown_and_rejects_stale_source` 在独立源缓冲区把“草稿”替换为“已确认”，对全部字节比对，旧版本写入不改变内容及修订。该结果仅覆盖直接局部编辑。

四项通过才进入 LL-03。若 Work Note 必测项失败，保留首个不符步骤，按计划 ADR-01 重新评估。若仅源文件字节检查失败，关闭普通 Markdown 编辑路径。回滚时移除实验目录，不改样本、根工作区或用户数据。

## LL-03 · 实机验证

[构建、验证步骤和结果](MAC.md)另列。LL-03 扩展了同一份锁文件。默认仍然关闭窗口依赖，增加一项 HTML 解析测试。原 LL-02 四项测试和历史结果适用于 64dee8a。
