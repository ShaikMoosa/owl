//! HIS-01 pure search/filter/group/pagination for large local histories.
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MediaKind {
    Image,
    Video,
    Gif,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryItem {
    pub id: String,
    pub filename: String,
    pub kind: MediaKind,
    pub created_at_ms: u64,
    pub pinned: bool,
}
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HistoryFilter {
    pub kind: Option<MediaKind>,
    pub query: String,
    pub pinned_only: bool,
    pub from_ms: Option<u64>,
    pub to_ms: Option<u64>,
}
pub fn query_history<'a>(items: &'a [HistoryItem], filter: &HistoryFilter) -> Vec<&'a HistoryItem> {
    let q = filter.query.trim().to_lowercase();
    let mut out: Vec<_> = items
        .iter()
        .filter(|i| {
            filter.kind.is_none_or(|k| i.kind == k)
                && (!filter.pinned_only || i.pinned)
                && filter.from_ms.is_none_or(|v| i.created_at_ms >= v)
                && filter.to_ms.is_none_or(|v| i.created_at_ms <= v)
                && (q.is_empty()
                    || i.filename.to_lowercase().contains(&q)
                    || i.id.to_lowercase().contains(&q))
        })
        .collect();
    out.sort_by(|a, b| {
        b.created_at_ms
            .cmp(&a.created_at_ms)
            .then_with(|| a.id.cmp(&b.id))
    });
    out
}
pub fn group_by_day(
    items: &[&HistoryItem],
    day_ms: u64,
) -> std::collections::BTreeMap<u64, Vec<String>> {
    if day_ms == 0 {
        return Default::default();
    }
    let mut groups = std::collections::BTreeMap::new();
    for i in items {
        groups
            .entry(i.created_at_ms / day_ms)
            .or_insert_with(Vec::new)
            .push(i.id.clone());
    }
    groups
}
pub fn paginate<'a>(
    items: &[&'a HistoryItem],
    offset: usize,
    limit: usize,
) -> Vec<&'a HistoryItem> {
    items
        .iter()
        .skip(offset)
        .take(limit.min(200))
        .copied()
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    fn item(id: &str, name: &str, kind: MediaKind, day: u64, pinned: bool) -> HistoryItem {
        HistoryItem {
            id: id.into(),
            filename: name.into(),
            kind,
            created_at_ms: day * 86_400_000 + 5,
            pinned,
        }
    }
    #[test]
    fn query_is_case_insensitive_newest_first_and_filters() {
        let items = vec![
            item("1", "Owl shot.png", MediaKind::Image, 2, false),
            item("2", "clip.mp4", MediaKind::Video, 3, true),
            item("3", "Owl loop.gif", MediaKind::Gif, 4, false),
        ];
        let out = query_history(
            &items,
            &HistoryFilter {
                query: "oWL".into(),
                ..Default::default()
            },
        );
        assert_eq!(
            out.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(),
            vec!["3", "1"]
        );
        assert_eq!(
            query_history(
                &items,
                &HistoryFilter {
                    kind: Some(MediaKind::Video),
                    ..Default::default()
                }
            )
            .len(),
            1
        );
        assert_eq!(
            query_history(
                &items,
                &HistoryFilter {
                    pinned_only: true,
                    ..Default::default()
                }
            )[0]
            .id,
            "2"
        );
        assert!(
            query_history(
                &items,
                &HistoryFilter {
                    from_ms: Some(3 * 86_400_000 + 6),
                    ..Default::default()
                }
            )
            .iter()
            .all(|i| i.id != "1")
        );
    }
    #[test]
    fn groups_by_day_and_paginates_large_history() {
        let items: Vec<_> = (0..500)
            .map(|i| HistoryItem {
                id: format!("{i:03}"),
                filename: format!("shot{i}.png"),
                kind: MediaKind::Image,
                created_at_ms: i,
                pinned: false,
            })
            .collect();
        let refs: Vec<_> = items.iter().collect();
        let groups = group_by_day(&refs, 100);
        assert_eq!(groups.len(), 5);
        let p1 = paginate(&refs, 0, 200);
        let p2 = paginate(&refs, 200, 200);
        assert_eq!(p1.len(), 200);
        assert_eq!(p2.len(), 200);
        assert_ne!(p1[0].id, p2[0].id);
        assert_eq!(paginate(&refs, 0, 1000).len(), 200);
        assert!(paginate(&refs, 500, 10).is_empty());
    }
}
