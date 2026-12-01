//! Fuzzy search: FTS5 trigram candidates → Rust re-rank (typo-tolerant).
use crate::error::AppError;
use rusqlite::{params_from_iter, Connection};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Status {
    InUse,
    Low,
    UsedUp,
    ExpiringSoon,
    Expired,
}

#[derive(Debug)]
pub struct Hit {
    pub id: i64,
    pub name: String,
    pub path: String,
    pub photo: Option<String>,
    pub expires_soon: bool,
    pub is_expired: bool,
    pub qty: i64,
    pub unit: String,
    pub is_low: bool,
    pub is_used_up: bool,
    pub score: u32,
}

pub fn tokenize(q: &str) -> Vec<String> {
    q.split_whitespace()
        .map(|t| t.trim_start_matches('#').to_lowercase())
        .filter(|t| !t.is_empty())
        .collect()
}

/// `"bat" OR "ate" OR …` across all tokens ≥ 3 chars. Quotes are escaped FTS5-style.
fn trigram_or(tokens: &[String]) -> String {
    let mut grams: Vec<String> = Vec::new();
    for t in tokens {
        let ch: Vec<char> = t.chars().collect();
        if ch.len() < 3 {
            continue;
        }
        for w in ch.windows(3) {
            let g: String = w.iter().collect();
            let g = format!("\"{}\"", g.replace('"', "\"\""));
            if !grams.contains(&g) {
                grams.push(g);
            }
        }
    }
    grams.join(" OR ")
}

fn score_token(t: &str, words: &[&str]) -> u32 {
    let mut best = 0;
    for w in words {
        if w.starts_with(t) {
            return 4;
        }
        if w.contains(t) {
            best = best.max(3);
            continue;
        }
        let len = t.chars().count();
        if len >= 4 {
            let lim = if len >= 6 { 2 } else { 1 };
            let prefix: String = w.chars().take(len + 1).collect();
            if strsim::levenshtein(t, &prefix).min(strsim::levenshtein(t, w)) <= lim {
                best = best.max(2);
            }
        }
    }
    best
}

pub fn search(
    c: &Connection,
    q: &str,
    tags: &[String],
    status: Option<Status>,
    limit: usize,
) -> Result<Vec<Hit>, AppError> {
    let tokens = tokenize(q);
    let mut where_: Vec<String> = Vec::new();
    let mut args: Vec<String> = Vec::new();

    if !tokens.is_empty() {
        let or = trigram_or(&tokens);
        if tokens.iter().all(|t| t.chars().count() >= 3) && !or.is_empty() {
            where_.push("item_fts MATCH ?".into());
            args.push(or);
        } else {
            // Trigram can't index < 3 chars: fall back to LIKE on the small FTS table.
            let mut likes = Vec::new();
            for t in &tokens {
                likes.push("(f.name LIKE ? OR f.tags LIKE ?)".to_string());
                args.push(format!("%{t}%"));
                args.push(format!("%{t}%"));
            }
            where_.push(likes.join(" AND "));
        }
    }
    for t in tags {
        where_.push("EXISTS (SELECT 1 FROM item_tag it JOIN tag tg ON tg.id = it.tag_id WHERE it.item_id = s.id AND tg.name = ?)".into());
        args.push(t.to_lowercase());
    }
    match status {
        Some(Status::InUse) => where_.push("s.in_use > 0".into()),
        Some(Status::Low) => where_.push("s.is_low".into()),
        Some(Status::UsedUp) => where_.push("s.is_used_up".into()),
        Some(Status::ExpiringSoon) => where_.push(
            "s.expires_on >= date('now','localtime')
             AND s.expires_on <= date('now','localtime','+30 days')"
                .into(),
        ),
        Some(Status::Expired) => where_.push("s.expires_on < date('now','localtime')".into()),
        None => {}
    }
    let sql = format!(
        "SELECT s.id, s.name, f.path, s.photo,
                COALESCE(s.expires_on >= date('now','localtime') AND s.expires_on <= date('now','localtime','+30 days'), 0),
                COALESCE(s.expires_on < date('now','localtime'), 0),
                s.qty, s.unit, s.is_low, s.is_used_up,
                f.name || ' ' || f.notes || ' ' || f.tags || ' ' || f.path
         FROM item_fts f JOIN item_status s ON s.id = f.rowid
         {} LIMIT 400",
        if where_.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", where_.join(" AND "))
        }
    );

    let mut st = c.prepare(&sql)?;
    let rows = st.query_map(params_from_iter(args.iter()), |r| {
        Ok((
            Hit {
                id: r.get(0)?,
                name: r.get(1)?,
                path: r.get(2)?,
                photo: r.get(3)?,
                expires_soon: r.get(4)?,
                is_expired: r.get(5)?,
                qty: r.get(6)?,
                unit: r.get(7)?,
                is_low: r.get(8)?,
                is_used_up: r.get(9)?,
                score: 0,
            },
            r.get::<_, String>(10)?,
        ))
    })?;

    let mut hits = Vec::new();
    for row in rows {
        let (mut hit, hay) = row?;
        let hay = hay.to_lowercase();
        let words: Vec<&str> = hay
            .split(|ch: char| !ch.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .collect();
        let mut total = 0;
        let mut ok = true;
        for t in &tokens {
            let s = score_token(t, &words);
            if s == 0 {
                ok = false;
                break;
            }
            total += s;
        }
        if ok {
            hit.score = total;
            hits.push(hit);
        }
    }
    hits.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    hits.truncate(limit);
    Ok(hits)
}

#[cfg(test)]
mod tests {
    use super::{search, Status};
    use rusqlite::Connection;

    fn database() -> Connection {
        let c = Connection::open_in_memory().expect("open in-memory database");
        c.execute_batch(include_str!("../migrations/0001_init.sql"))
            .expect("apply schema");
        c.execute_batch(include_str!("../migrations/0002_soft_delete_users.sql"))
            .expect("apply user migration");
        c.execute_batch(include_str!("../migrations/0003_item_expiration.sql"))
            .expect("apply expiration migration");
        c.execute(
            "INSERT INTO location(name,kind) VALUES ('Pantry','Room')",
            [],
        )
        .expect("insert location");
        c.execute_batch(
            "INSERT INTO item(name,location_id,expires_on) VALUES
             ('Expired',1,date('now','localtime','-1 day')),
             ('Today',1,date('now','localtime')),
             ('Soon',1,date('now','localtime','+30 days')),
             ('Later',1,date('now','localtime','+31 days'));",
        )
        .expect("insert items");
        crate::repo::items::reindex(&c, &[1, 2, 3, 4]).expect("index items");
        c
    }

    #[test]
    fn expiration_filters_include_today_and_thirty_day_boundary() {
        let c = database();
        let soon =
            search(&c, "", &[], Some(Status::ExpiringSoon), 100).expect("search expiring items");
        let soon_names: Vec<_> = soon.iter().map(|hit| hit.name.as_str()).collect();
        assert_eq!(soon_names, ["Soon", "Today"]);
        assert!(soon.iter().all(|hit| hit.expires_soon && !hit.is_expired));

        let expired =
            search(&c, "", &[], Some(Status::Expired), 100).expect("search expired items");
        assert_eq!(
            expired
                .iter()
                .map(|hit| hit.name.as_str())
                .collect::<Vec<_>>(),
            ["Expired"]
        );
        assert!(expired[0].is_expired && !expired[0].expires_soon);
    }
}
