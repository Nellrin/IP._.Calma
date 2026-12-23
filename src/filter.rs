//! Shows or hides tasks by tag. The filter only changes what is displayed.

use std::borrow::Cow;
use std::collections::BTreeSet;

use crate::model::{NO_TAG, Store};

/// Tags per page in the filter window.
pub const PAGE: usize = 4;

/// Ignores case and accents, so that "cafe" finds "Café".
fn fold(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            c => c,
        })
        .collect()
}

/// The tags in use, in alphabetical order; "Untagged" last, if any task has none.
pub fn tags(store: &Store) -> Vec<String> {
    let mut list: Vec<String> = store
        .tasks
        .iter()
        .flat_map(|t| t.tags.iter().cloned())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    list.sort_by_cached_key(|t| fold(t));
    if store.tasks.iter().any(|t| t.tags.is_empty()) {
        list.push(NO_TAG.to_string());
    }
    list
}

/// The tags on one page of the search, the page (kept within bounds) and the page count.
pub fn page<'a>(tags: &'a [String], query: &str, page: usize) -> (Vec<&'a str>, usize, usize) {
    let query = fold(query.trim());
    let found: Vec<&str> = tags
        .iter()
        .map(String::as_str)
        .filter(|t| fold(t).contains(&query))
        .collect();
    let pages = found.len().div_ceil(PAGE).max(1);
    let page = page.min(pages - 1);
    let shown = found.into_iter().skip(page * PAGE).take(PAGE).collect();
    (shown, page, pages)
}

/// What is shown: a task appears if any of its tags is visible. Visible tags move
/// to the front, so that they provide the group and the colour.
pub fn visible<'a>(store: &'a Store, hidden: &BTreeSet<String>) -> Cow<'a, Store> {
    if hidden.is_empty() {
        return Cow::Borrowed(store);
    }
    let mut shown = store.clone();
    shown.tasks.retain(|t| {
        if t.tags.is_empty() {
            !hidden.contains(NO_TAG)
        } else {
            t.tags.iter().any(|tag| !hidden.contains(tag))
        }
    });
    for t in &mut shown.tasks {
        t.tags.sort_by_key(|tag| hidden.contains(tag));
    }
    Cow::Owned(shown)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Task;

    fn store() -> Store {
        let mut store = Store::default();
        for (name, tags) in [
            ("a", vec!["Work", "Urgent"]),
            ("b", vec!["Café"]),
            ("c", vec![]),
            ("d", vec!["home", "Zoo"]),
        ] {
            store.upsert(Task {
                name: name.into(),
                tags: tags.into_iter().map(String::from).collect(),
                ..Task::default()
            });
        }
        store
    }

    fn names(store: &Store, hidden: &[&str]) -> Vec<String> {
        let hidden = hidden.iter().map(|t| t.to_string()).collect();
        visible(store, &hidden)
            .tasks
            .iter()
            .map(|t| format!("{}:{}", t.name, t.primary_tag()))
            .collect()
    }

    #[test]
    fn a_task_shows_while_one_of_its_tags_does() {
        let s = store();
        assert_eq!(names(&s, &[]).len(), 4);
        // Still visible through its other tag, which now provides the group.
        assert_eq!(names(&s, &["Work"])[0], "a:Urgent");
        assert_eq!(
            names(&s, &["Work", "Urgent", "Untagged"]),
            ["b:Café", "d:home"]
        );
        // The filter leaves the stored data alone.
        assert_eq!(s.tasks[0].tags, ["Work", "Urgent"]);
    }

    #[test]
    fn four_tags_a_page_and_search_ignores_accents() {
        let all = tags(&store());
        assert_eq!(all, ["Café", "home", "Urgent", "Work", "Zoo", "Untagged"]);
        assert_eq!(
            page(&all, "", 0),
            (vec!["Café", "home", "Urgent", "Work"], 0, 2)
        );
        assert_eq!(page(&all, "", 9), (vec!["Zoo", "Untagged"], 1, 2));
        assert_eq!(page(&all, " CAFE ", 1), (vec!["Café"], 0, 1));
        assert_eq!(page(&all, "nothing", 0), (vec![], 0, 1));
    }
}
