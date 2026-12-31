//! Fuzzy application search and result ranking.
//!
//! Matching is case-insensitive Unicode. A prefix match ranks above an
//! in-word substring, which in turn ranks above a fuzzy subsequence. Fuzzy
//! matches prefer contiguous characters and word boundaries. With an empty
//! query, pinned applications come first (in taskbar order), then frequently
//! and recently used apps, then the rest alphabetically.

/// A candidate passed to [`rank`].
#[derive(Debug, Clone, Copy)]
pub struct Candidate<'a> {
    /// Stable desktop file id (or the raw line in dmenu mode).
    pub id: &'a str,
    /// Display name.
    pub name: &'a str,
    /// Position in `pinned.toml`, when pinned.
    pub pinned_rank: Option<usize>,
    /// Launch-history score at the current time.
    pub history_score: f64,
}

/// Returns candidate indices in display order, capped at `max_results`.
#[must_use]
pub fn rank(
    query: &str,
    candidates: &[Candidate<'_>],
    fuzzy: bool,
    max_results: usize,
) -> Vec<usize> {
    let max_results = max_results.max(1);
    let query = query.trim();
    if query.is_empty() {
        let mut indices: Vec<usize> = (0..candidates.len()).collect();
        indices.sort_by(|&left, &right| {
            let left_candidate = &candidates[left];
            let right_candidate = &candidates[right];
            match (left_candidate.pinned_rank, right_candidate.pinned_rank) {
                (Some(a), Some(b)) => a.cmp(&b),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => {
                    let left_history = left_candidate.history_score > 0.0;
                    let right_history = right_candidate.history_score > 0.0;
                    match (left_history, right_history) {
                        (true, false) => std::cmp::Ordering::Less,
                        (false, true) => std::cmp::Ordering::Greater,
                        (true, true) => right_candidate
                            .history_score
                            .total_cmp(&left_candidate.history_score),
                        (false, false) => std::cmp::Ordering::Equal,
                    }
                    .then_with(|| {
                        left_candidate
                            .name
                            .to_lowercase()
                            .cmp(&right_candidate.name.to_lowercase())
                    })
                    .then_with(|| left_candidate.id.cmp(right_candidate.id))
                }
            }
        });
        indices.truncate(max_results);
        return indices;
    }

    let mut scored: Vec<(usize, f64)> = candidates
        .iter()
        .enumerate()
        .filter_map(|(index, candidate)| {
            let score = match_score(query, candidate.name, candidate.id, fuzzy)?;
            Some((index, score))
        })
        .collect();
    scored.sort_by(|&(left_index, left_score), &(right_index, right_score)| {
        let left = &candidates[left_index];
        let right = &candidates[right_index];
        right_score
            .total_cmp(&left_score)
            .then_with(|| match (left.pinned_rank, right.pinned_rank) {
                (Some(a), Some(b)) => a.cmp(&b),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            })
            .then_with(|| right.history_score.total_cmp(&left.history_score))
            .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
            .then_with(|| left.id.cmp(right.id))
    });
    scored.truncate(max_results);
    scored.into_iter().map(|(index, _)| index).collect()
}

/// Best match score for `query` against an application's name and id.
#[must_use]
pub fn match_score(query: &str, name: &str, id: &str, fuzzy: bool) -> Option<f64> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return Some(0.0);
    }
    let name_lower = name.to_lowercase();
    let id_lower = id.to_lowercase();
    let name_score = score_candidate(&query, &name_lower, fuzzy).map(|score| score + 50.0);
    let id_score = score_candidate(&query, &id_lower, fuzzy);
    match (name_score, id_score) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (Some(score), None) | (None, Some(score)) => Some(score),
        (None, None) => None,
    }
}

fn score_candidate(query: &str, candidate: &str, fuzzy: bool) -> Option<f64> {
    if let Some(position) = candidate.find(query) {
        let base = if position == 0 { 10_000.0 } else { 5_000.0 };
        return Some(base - position as f64 * 4.0 + query.chars().count() as f64 * 10.0);
    }
    if !fuzzy {
        return None;
    }
    fuzzy_subsequence_score(query, candidate)
}

/// Greedy subsequence match with bonuses for contiguous characters and
/// matches at the start of a word.
fn fuzzy_subsequence_score(query: &str, candidate: &str) -> Option<f64> {
    let query_chars: Vec<char> = query.chars().collect();
    let candidate_chars: Vec<char> = candidate.chars().collect();
    if query_chars.is_empty() {
        return Some(0.0);
    }
    if query_chars.len() > candidate_chars.len() {
        return None;
    }
    let mut query_index = 0;
    let mut previous_match: Option<usize> = None;
    let mut score = 0.0;
    for (index, ch) in candidate_chars.iter().enumerate() {
        if query_index >= query_chars.len() {
            break;
        }
        if *ch != query_chars[query_index] {
            continue;
        }
        score += 100.0;
        if index == 0 {
            score += 40.0;
        } else {
            let previous = candidate_chars[index - 1];
            if matches!(previous, ' ' | '-' | '_' | '.' | '/' | '(' | '[') {
                score += 35.0;
            }
            if previous_match == Some(index - 1) {
                score += 50.0;
            }
        }
        score -= index as f64 * 0.5;
        previous_match = Some(index);
        query_index += 1;
    }
    if query_index == query_chars.len() {
        Some(score)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate<'a>(
        id: &'a str,
        name: &'a str,
        pinned_rank: Option<usize>,
        history_score: f64,
    ) -> Candidate<'a> {
        Candidate {
            id,
            name,
            pinned_rank,
            history_score,
        }
    }

    #[test]
    fn prefix_ranks_above_substring_and_fuzzy() {
        let query = "term";
        let prefix = match_score(query, "Terminal", "terminal", true).expect("prefix");
        let substring = match_score(query, "QTerminal", "qterminal", true).expect("substring");
        let fuzzy = match_score(query, "Tiled Editor", "tiled-editor", true);
        assert!(prefix > substring);
        assert!(fuzzy.is_none());
        let fuzzy = match_score("trmnl", "Terminal", "terminal", true).expect("fuzzy");
        assert!(substring > fuzzy);
        assert!(match_score("xyz", "Terminal", "terminal", true).is_none());
    }

    #[test]
    fn fuzzy_prefers_word_boundaries_and_contiguous_matches() {
        let boundary = fuzzy_subsequence_score("pc", "pixel camera").expect("boundary");
        let scattered = fuzzy_subsequence_score("pc", "picture cache").expect("scattered");
        assert!(boundary > scattered);
        let contiguous = fuzzy_subsequence_score("cam", "camera").expect("contiguous");
        let gaps = fuzzy_subsequence_score("cam", "c a m").expect("gaps");
        assert!(contiguous > gaps);
    }

    #[test]
    fn fuzzy_can_be_disabled() {
        assert!(match_score("trmnl", "Terminal", "terminal", true).is_some());
        assert!(match_score("trmnl", "Terminal", "terminal", false).is_none());
        assert!(match_score("term", "QTerminal", "qterminal", false).is_some());
    }

    #[test]
    fn matching_is_case_insensitive_for_cyrillic() {
        assert!(match_score("файл", "Файлы", "files", false).is_some());
        assert!(match_score("ТЕРМ", "Терминал", "qterminal", true).is_some());
    }

    #[test]
    fn empty_query_orders_pinned_history_and_alphabetical() {
        let candidates = [
            candidate("zeta", "Zeta", None, 0.0),
            candidate("old", "Old", None, 2.0),
            candidate("pinned-b", "Pinned B", Some(1), 0.0),
            candidate("pinned-a", "Pinned A", Some(0), 0.0),
            candidate("alpha", "alpha", None, 0.0),
            candidate("recent", "Recent", None, 5.0),
        ];
        let order = rank("", &candidates, true, 10);
        let ids: Vec<&str> = order.iter().map(|&i| candidates[i].id).collect();
        assert_eq!(
            ids,
            vec!["pinned-a", "pinned-b", "recent", "old", "alpha", "zeta"]
        );
    }

    #[test]
    fn query_results_are_ranked_and_capped() {
        let candidates = [
            candidate("qterminal", "QTerminal", None, 0.0),
            candidate("terminal", "Terminal", Some(0), 0.0),
            candidate("tiled", "Tiled Editor", None, 5.0),
            candidate("files", "Files", None, 0.0),
        ];
        let order = rank("term", &candidates, true, 2);
        let ids: Vec<&str> = order.iter().map(|&i| candidates[i].id).collect();
        assert_eq!(ids, vec!["terminal", "qterminal"]);
        assert!(rank("notfound", &candidates, true, 5).is_empty());
        assert_eq!(rank("", &candidates, true, 1).len(), 1);
    }
}
