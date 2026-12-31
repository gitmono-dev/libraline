//! A local, disposable view. Suppression events are part of the Note, while
//! candidate text, lineage and de-duplication tables are reconstructed on replay.
use crate::{
    Document, Id, Kind,
    access::{Access, excerpt, safe_text},
    collaboration::{Child, Report, Submission},
    revision::Versions,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap as Map, BTreeSet as Set};
use unicode_normalization::UnicodeNormalization;
use unicode_segmentation::UnicodeSegmentation;

pub type Key = [u8; 32];
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Suppression {
    pub source: Id,
    pub revision: u64,
    pub rule: u16,
    pub key: Key,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub doc: Id,
    pub identity: Suppression,
    pub agent: Option<Id>,
    pub text: String,
}
#[derive(Default)]
pub struct Candidates {
    rows: Map<Id, Candidate>,
    // Verify the exact event-time digest even if a later extractor
    // shortens or excludes that source. Only the current text is displayed.
    known: Map<(Id, u16), (Id, Suppression)>,
    explicit: Set<Id>,
    // Retain alternate versions of the same source, even after deletion.
    aliases: Map<Id, Set<Key>>,
    derived: Map<Id, Set<Id>>,
    pub suppressed: Set<Id>,
    keys: Set<Key>,
    pub frozen: Set<Id>,
}
fn normalize(text: &str) -> String {
    text.nfkc()
        .flat_map(char::to_lowercase)
        .filter(|c| {
            !c.is_whitespace() && !c.is_ascii_punctuation() && !"，。！？、：；“”‘’".contains(*c)
        })
        .collect()
}
// Check the full visible block before omitting code, link text, or aliases.
// Never follow references. A credential label and value may span different marks.
fn sensitive(text: &str) -> bool {
    let compact = text
        .nfkc()
        .flat_map(char::to_lowercase)
        .filter(|c| c.is_alphanumeric())
        .collect::<String>();
    [
        "密碼",
        "憑證",
        "驗證碼",
        "動態碼",
        "口訣",
        "授權碼",
        "安全碼",
        "金鑰",
        "私鑰",
        "密鑰",
        "秘鑰",
        "恢復碼",
        "通行碼",
        "認證碼",
        "助記詞",
        "銀行卡",
        "登入碼",
        "登录码",
        "校验码",
        "密文",
        "校驗碼",
        "密码",
        "凭证",
        "验证码",
        "口令",
        "密钥",
        "授权码",
        "安全码",
        "银行卡",
        "认证码",
        "私钥",
        "秘钥",
        "恢复码",
        "动态码",
        "通行码",
        "助记词",
        "令牌",
        "密令",
        "password",
        "passwd",
        "passcode",
        "passphrase",
        "pin",
        "otp",
        "pwd",
        "cvv",
        "cvc",
        "token",
        "credential",
        "secret",
        "keyid",
        "apikey",
        "accesskey",
        "privatekey",
        "bearer",
        "authorization",
        "cookie",
        "sshkey",
        "oauth",
        "sessionid",
        "onetimecode",
        "recoverycode",
        "mnemonic",
        "seedphrase",
        "sessionkey",
        "signaturekey",
        "clientkey",
        "пароль",
        "contraseña",
        "passwort",
        "motdepasse",
        "パスワード",
        "비밀번호",
    ]
    .iter()
    .any(|word| compact.contains(word))
        || text
            .nfkc()
            .collect::<String>()
            .split(|c: char| !c.is_alphanumeric() && c != '-' && c != '_')
            .any(|part| {
                let part = part.to_lowercase();
                ["sk-", "ghp_", "github_pat_", "akia", "xox", "eyj"]
                    .iter()
                    .any(|prefix| part.starts_with(prefix))
            })
}
fn sentence(text: &str) -> Option<String> {
    if sensitive(text)
        || text
            .split(|c: char| !c.is_ascii_digit())
            .any(|digits| digits.len() >= 6)
    {
        return None;
    }
    extract(text, true)
}
fn extract(text: &str, current: bool) -> Option<String> {
    let normalized = normalize(text);
    if normalized.is_empty()
        || [
            "password",
            "passwd",
            "secret",
            "credential",
            "token",
            "apikey",
            "accesskey",
            "privatekey",
            "bearer",
            "authorization",
            "cookie",
            "密码",
            "口令",
            "密钥",
            "凭证",
            "令牌",
            "验证码",
            "助记词",
            "sshkey",
            "oauth",
            "sessionid",
            "pin码",
        ]
        .iter()
        .any(|word| normalized.contains(word))
        || text.contains(['@', '`', '[', ']', '{', '}', '='])
        || text
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
        || text
            .split(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '-' | '_'))
            .any(|s| {
                s.len() >= 24
                    || ["sk-", "ghp_", "github_pat_", "AKIA", "xox", "eyJ"]
                        .iter()
                        .any(|prefix| s.starts_with(prefix))
            })
    {
        return None;
    }
    let safe = safe_text(text)?;
    let first = safe
        .split(|ch| {
            matches!(ch, '。' | '！' | '？' | '!' | '?' | '.' | '\n') || (current && ch == '…')
        })
        .map(str::trim)
        .find(|s| !s.is_empty())?;
    let short = first.graphemes(true).take(160).collect::<String>();
    (!normalize(&short).is_empty()).then_some(short)
}
impl Candidates {
    fn add(&mut self, doc: Id, id: Id, revision: u64, agent: Option<Id>, raw: &str) {
        for (rule, output) in [(1, extract(raw, false)), (2, sentence(raw))] {
            let Some(text) = output else { continue };
            let key: Key = Sha256::digest(normalize(&text)).into();
            let identity = Suppression {
                source: id,
                revision,
                rule,
                key,
            };
            self.known.insert((id, rule), (doc, identity));
            self.aliases.entry(id).or_default().insert(key);
            if rule == 2 {
                self.rows.insert(
                    id,
                    Candidate {
                        doc,
                        identity,
                        agent,
                        text,
                    },
                );
            }
        }
    }
    pub fn legacy_key(&self, source: Id) -> Option<Suppression> {
        self.known.get(&(source, 1)).map(|(_, s)| *s)
    }
    pub(crate) fn observe(&mut self, d: &Document, v: &Versions) {
        self.known.retain(|(id, _), (doc, identity)| {
            *doc != d.id || self.derived.contains_key(id) || v.block(*id) == Some(identity.revision)
        });
        self.rows.retain(|_, c| {
            c.doc != d.id
                || c.agent.is_some()
                || v.block(c.identity.source) == Some(c.identity.revision)
        });
        for b in &d.blocks {
            if !self.rows.contains_key(&b.id)
                && matches!(b.content.kind, Kind::Decision | Kind::Task { .. })
                && let (Some(value), Some(revision)) = (excerpt(b), v.block(b.id))
            {
                let excluded = sensitive(&b.content.body.plain());
                self.add(d.id, b.id, revision, None, &value);
                if excluded {
                    self.rows.remove(&b.id);
                }
            }
        }
        self.propagate();
    }
    pub(crate) fn child(&mut self, doc: Id, c: &Child, parents: Set<Id>) {
        if let Submission::Append(a) = &c.submission
            && matches!(a.kind, Report::Rationale | Report::Result)
        {
            self.derived.insert(c.id, parents);
            self.add(doc, c.id, c.revision, Some(c.actor), &a.text);
            self.propagate();
        }
    }
    pub(crate) fn suppress(&mut self, doc: Id, s: Suppression) -> bool {
        if self.known.get(&(s.source, s.rule)) != Some(&(doc, s)) || !self.explicit.insert(s.source)
        {
            return false;
        }
        self.suppressed.insert(s.source);
        self.keys.insert(s.key);
        self.propagate();
        true
    }
    fn propagate(&mut self) {
        if self.suppressed.is_empty() {
            return;
        }
        loop {
            let before = (self.suppressed.len(), self.keys.len());
            for (id, keys) in &self.aliases {
                if self.suppressed.contains(id)
                    || !keys.is_disjoint(&self.keys)
                    || self
                        .derived
                        .get(id)
                        .is_some_and(|parents| !parents.is_disjoint(&self.suppressed))
                {
                    self.suppressed.insert(*id);
                    self.keys.extend(keys);
                }
            }
            if before == (self.suppressed.len(), self.keys.len()) {
                return;
            }
        }
    }
    pub fn overlay(&mut self, latest: &Self) {
        self.suppressed.extend(&latest.suppressed);
        self.keys.extend(&latest.keys);
        self.propagate();
    }
    pub fn freeze(&mut self) {
        self.frozen.extend(self.aliases.keys());
    }
}
impl Access {
    pub fn candidates(&self, doc: Id, v: &Versions) -> Vec<&Candidate> {
        let mut seen = Set::new();
        self.candidate_sources(doc, v)
            .into_iter()
            .filter(|c| seen.insert(c.identity.key))
            .collect()
    }
    /// The owner index preserves source identities even for identical text.
    pub fn candidate_sources(&self, doc: Id, v: &Versions) -> Vec<&Candidate> {
        self.candidates
            .rows
            .values()
            .filter(|c| {
                let id = c.identity.source;
                c.doc == doc
                    && !self.candidates.suppressed.contains(&id)
                    && self.children.get(&id).is_none_or(|child| {
                        let grant = &self.grants[&child.grant];
                        !self.cross_derived(v, &grant.clips)
                            && !self.stale_evidence.contains(&child.grant)
                            && !child.stale(grant, v)
                            && self.restrictions(v, &grant.clips).is_disjoint(&self.frozen)
                    })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn credential_labels_before_rich_redaction() {
        use crate::{Block, Body, Content, Marks, Span};
        let doc = Id::encode([1; 12]);
        let mut blocks = vec![];
        for (n, label) in [
            "PIN",
            "登入密碼",
            "Pa ss Wo rd",
            "金鑰",
            "令牌",
            "验证码",
            "ＰＩＮ",
            "Bearer",
            "Session Key",
        ]
        .into_iter()
        .enumerate()
        {
            let id = Id::encode([10 + n as u8; 12]);
            let body = Body(vec![
                Span::Text(
                    label.into(),
                    Marks {
                        code: true,
                        ..Default::default()
                    },
                ),
                Span::Text("：1234".into(), Default::default()),
            ]);
            blocks.push(std::sync::Arc::new(Block {
                id,
                depth: 0,
                content: Content {
                    kind: Kind::Task { done: false },
                    body,
                    ..Default::default()
                },
            }));
        }
        let d = Document {
            id: doc,
            title: "测试".into(),
            revision: 1,
            blocks,
        };
        let mut a = Access::default();
        let v = Versions::baseline(&d).unwrap();
        a.observe(&d, &v);
        assert!(a.candidates(doc, &v).is_empty());
        assert!(sensitive("登入密碼：abcd"));
    }
    #[test]
    fn grapheme_boundary_and_exclusions() {
        let emoji = "👩‍💻".repeat(161);
        let line = format!("。\n{emoji}。后句");
        assert_eq!(sentence(&line), Some("👩‍💻".repeat(160)));
        for private in [
            "银行卡 PIN：1234",
            "ＰＩＮ：1234",
            "password: sample",
            "CVV 012",
            "OTP 993313",
            "动态码：1234",
            "Passcode: test",
            "密码：示例",
            "授权 token: value",
            "https://example.invalid",
            "API_KEY example",
            "BearEr example",
            "ghp_example",
            "一段文字。密码：示例",
            "   ",
        ] {
            assert!(sentence(private).is_none());
        }
        assert_eq!(normalize("审查Ａ！"), normalize(" 审 查 a "));
    }
    #[test]
    fn rule_change_cannot_restore_legacy_or_alternate_excerpt() {
        let [doc, x, y, z] = [1, 2, 3, 4].map(|n| Id::encode([n; 12]));
        let mut prior = Candidates::default();
        prior.add(doc, x, 1, None, "旧摘要。第二句");
        let key = prior.rows[&x].identity;
        assert!(prior.suppress(doc, key));
        // Simulate a second extractor emitting the last sentence instead of the first.
        let mut next = Candidates::default();
        for (id, text) in [(x, "旧摘要。第二句"), (y, "第二句"), (z, "旧摘要")] {
            next.add(doc, id, 1, None, text.rsplit('。').next().unwrap());
            next.rows.get_mut(&id).unwrap().identity.rule = 2;
        }
        next.overlay(&prior);
        assert_eq!(next.suppressed, Set::from([x, y, z]));
    }
}
