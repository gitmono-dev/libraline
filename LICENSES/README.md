# License scope

| Material | License text |
| --- | --- |
| Original LibraLine material | [Apache-2.0](Apache-2.0.txt), identical to the root [LICENSE](../LICENSE) |
| KaTeX fonts embedded by ratex-katex-fonts | [SIL Open Font License 1.1](KaTeX/OFL.txt) and [font notice](KaTeX/FONT_NOTICE.txt) |
| Material adapted from Libra’s `docs/development/plan/plan-template.md` v2.19 in the [LibraLine plan template](../docs/plan-template.md) | [MIT](MIT.txt), including the original copyright notices |

The MIT notice covers the upstream material. It does not offer a second license for the entire project.

The local macOS test app includes the std-only `libraline-mcp` companion under the same project license. The packaging step writes `Contents/Resources/DEPENDENCIES.txt` from Cargo's normal host dependency tree for both executables. `Notices/` collects top-level license and attribution files available in those local crate packages. Some crates supply only metadata. This inventory is for local testing and requires a separate completeness check before public distribution.
