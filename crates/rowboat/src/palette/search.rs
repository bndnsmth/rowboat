//! Stable ranking. Names beat metadata and body text. Never use fuzzy matching
//! on SQL: distant letters in a long query would match almost anything.
use super::{Item, MAX_MATCHES, Target};
use std::collections::HashMap;

fn fuzzy(text: &str, word: &str) -> Option<usize> {
    let mut rest = text;
    let mut gap = 0;
    let mut start = 0;
    for (i, ch) in word.chars().enumerate() {
        let pos = rest.find(ch)?;
        if i == 0 {
            start = pos;
        } else {
            gap += pos;
        }
        rest = &rest[pos + ch.len_utf8()..];
    }
    // Don't turn short searches like "run" into unrelated, far-apart hits.
    let max_gap = if word.len() <= 3 { 2 } else { word.len() * 2 };
    (gap <= max_gap).then_some(start + 2 * gap)
}

fn rank(
    item: &Item,
    filter: &str,
    words: &[&str],
    saved: &HashMap<&str, &str>,
) -> Option<(u8, usize)> {
    let title = item.title.trim_end_matches('…').to_lowercase();
    let aliases = match item.target {
        Target::Command(c) => c.aliases(),
        _ => "",
    };
    if title == filter || aliases.split('|').any(|a| a == filter) {
        return Some((0, 0));
    }
    if let Target::Table(t) = &item.target {
        let bare = t.name.to_lowercase();
        if bare == filter {
            return Some((1, 0));
        }
        if bare.starts_with(filter) {
            return Some((2, 0));
        }
    }
    if title.starts_with(filter) {
        return Some((2, 0));
    }
    let detail = if matches!(item.target, Target::Command(_)) {
        String::new()
    } else {
        item.detail.to_lowercase()
    };
    let mut sql = None;
    let mut rank = (3, 0);
    for &word in words {
        if title.contains(word) {
            continue;
        }
        if aliases.contains(word) || detail.contains(word) {
            rank.0 = rank.0.max(4);
            continue;
        }
        if let Target::Favorite(id) = &item.target
            && let Some(body) = saved.get(id.as_str())
            && sql
                .get_or_insert_with(|| body.to_lowercase())
                .contains(word)
        {
            rank.0 = rank.0.max(5);
            continue;
        }
        if word.chars().count() < 2 {
            return None;
        }
        let gap = fuzzy(&title, word)
            .or_else(|| aliases.split('|').filter_map(|a| fuzzy(a, word)).min())?;
        rank = (6, rank.1 + gap);
    }
    Some(rank)
}

pub(super) fn search(
    mut items: Vec<Item>,
    filter: &str,
    saved: &[rowboat_services::Snippet],
) -> Vec<Item> {
    let filter = filter.trim().to_lowercase();
    if filter.is_empty() {
        items.truncate(MAX_MATCHES);
        return items;
    }
    let saved = saved
        .iter()
        .map(|s| (s.id.as_str(), s.sql.as_str()))
        .collect();
    let words = filter.split_whitespace().collect::<Vec<_>>();
    let mut found = items
        .into_iter()
        .filter_map(|item| Some((rank(&item, &filter, &words, &saved)?, item)))
        .collect::<Vec<_>>();
    found.sort_by_key(|(score, _)| *score);
    found
        .into_iter()
        .take(MAX_MATCHES)
        .map(|(_, item)| item)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::Command;
    fn item(title: &str) -> Item {
        Item::new(Target::Tab(0), title, "SQL tab", None)
    }

    #[test]
    fn exact_prefix_words_and_subsequences_are_stable() {
        let result = search(
            vec![
                item("Show query history"),
                item("Query"),
                item("Query tools"),
                item("Query 2"),
                item("Quavery"),
                item("Other"),
            ],
            "query",
            &[],
        );
        assert_eq!(
            result.iter().map(|i| i.title.as_str()).collect::<Vec<_>>(),
            [
                "Query",
                "Query tools",
                "Query 2",
                "Show query history",
                "Quavery"
            ]
        );
        assert_eq!(
            search(result, "HISTORY qry", &[])[0].title,
            "Show query history"
        );
        let workspace = Item::new(
            Target::Command(Command::SwitchWorkspace),
            "Switch workspace…",
            "",
            None,
        );
        assert_eq!(search(vec![workspace.clone()], "sw ws", &[]).len(), 1);
        assert_eq!(search(vec![workspace], "change database", &[]).len(), 1);
        assert!(search(vec![item("Refresh SQL suggestions")], "run", &[]).is_empty());
    }

    #[test]
    fn qualified_and_bare_names_beat_prefixes_even_beyond_display_limit() {
        let mut items = (0..100)
            .map(|i| item(&format!("Invoices {i}")))
            .collect::<Vec<_>>();
        for schema in ["archive", "billing"] {
            let table = rowboat_core::TableRef {
                schema: schema.into(),
                name: "Invoices".into(),
            };
            items.push(Item::new(
                Target::Table(table),
                format!("{schema}.Invoices"),
                "Table",
                None,
            ));
        }
        let found = search(items, "invoices", &[]);
        assert_eq!(found.len(), MAX_MATCHES);
        assert_eq!(found[0].title, "archive.Invoices");
        assert_eq!(found[1].title, "billing.Invoices");
        assert_eq!(
            search(found, "BILLING.invoices", &[])[0].title,
            "billing.Invoices"
        );
    }
}
