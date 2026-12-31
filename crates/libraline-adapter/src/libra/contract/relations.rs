//! Explicit edge fixtures. Neither timestamp nor parent is an edge.
//! No transcript, durable locator, MCP payload or permission is produced.
use super::{Read, key, oid, sample};
use crate::{Failure, Result};
use libraline_core::evidence::{Key, Oid};
#[derive(Clone, Debug, Eq, PartialEq)]
struct Edge {
    commit: Oid,
    session: Key,
    session_version: Key,
    checkpoint: Key,
    checkpoint_version: Key,
    relation: Key,
}
#[derive(Clone, Debug, Eq, PartialEq)]
enum Projection {
    Complete(Vec<Edge>),
    Partial(Vec<Edge>),
    NotCollected,
    Unsupported,
    Failed,
}
fn verify(expected: &Read, received: &Read, truth: &Projection, page: &Projection) -> Result<()> {
    if !expected.redb || expected != received || page != truth {
        return Err(Failure::Changed);
    }
    let rows = match page {
        Projection::Complete(rows) | Projection::Partial(rows) => rows,
        _ => return Ok(()),
    };
    if rows.len() > 100 {
        return Err(Failure::Incomplete);
    }
    let mut keys = std::collections::BTreeSet::new();
    for e in rows {
        if e.commit.algorithm() != expected.algorithm
            || !keys.insert((
                e.session.as_str(),
                e.checkpoint.as_str(),
                e.relation.as_str(),
            ))
        {
            return Err(Failure::Invalid);
        }
    }
    Ok(())
}
fn edge(i: usize) -> Edge {
    Edge {
        commit: oid(2),
        session: key("codex__123e4567-e89b-12d3-a456-426614174000"),
        session_version: key("s1"),
        checkpoint: key(&format!("cp{i:02}")),
        checkpoint_version: key("v1"),
        relation: key("explicit-fixture"),
    }
}
#[test]
fn ll52_explicit_link_only() {
    let a = sample();
    let truth = Projection::Complete(vec![edge(1), edge(2)]);
    verify(&a, &a, &truth, &truth).unwrap();
    for invalid in [
        Edge {
            session: key("other"),
            ..edge(1)
        },
        Edge {
            commit: oid(1),
            ..edge(1)
        },
        Edge {
            session_version: key("s2"),
            ..edge(1)
        },
        Edge {
            checkpoint_version: key("v2"),
            ..edge(1)
        },
        Edge {
            relation: key("parent"),
            ..edge(1)
        },
        Edge {
            relation: key("same_time"),
            ..edge(1)
        },
    ] {
        assert!(
            verify(
                &a,
                &a,
                &truth,
                &Projection::Complete(vec![invalid, edge(2)])
            )
            .is_err()
        );
    }
    for b in [
        Read {
            repo: key("B"),
            ..sample()
        },
        Read {
            generation: key("stale"),
            ..sample()
        },
    ] {
        assert!(verify(&a, &b, &truth, &truth).is_err())
    }
    let duplicate = Projection::Complete(vec![edge(1), edge(1)]);
    assert_eq!(
        verify(&a, &a, &duplicate, &duplicate),
        Err(Failure::Invalid)
    )
}
#[test]
fn ll52_coverage_is_not_row_count() {
    let a = sample();
    let cases = [
        Projection::Complete(vec![]),
        Projection::NotCollected,
        Projection::Partial(vec![]),
        Projection::Unsupported,
        Projection::Failed,
    ];
    for truth in &cases {
        for returned in &cases {
            assert_eq!(verify(&a, &a, truth, returned).is_ok(), truth == returned)
        }
    }
    let all: Vec<_> = (1..=201).map(edge).collect();
    let first = all[..100].to_vec();
    let truth = Projection::Partial(first.clone());
    verify(&a, &a, &truth, &truth).unwrap();
    assert!(verify(&a, &a, &truth, &Projection::Complete(first)).is_err());
    let over = Projection::Complete(all);
    assert_eq!(verify(&a, &a, &over, &over), Err(Failure::Incomplete))
}
