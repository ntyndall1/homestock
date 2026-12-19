use rusqlite::Connection;
use std::{cmp::Ordering, iter::Peekable, str::Chars};

pub fn compare(left: &str, right: &str) -> Ordering {
    let mut left = left.chars().peekable();
    let mut right = right.chars().peekable();

    loop {
        match (left.peek().copied(), right.peek().copied()) {
            (Some(a), Some(b)) if a.is_ascii_digit() && b.is_ascii_digit() => {
                let a = take_digits(&mut left);
                let b = take_digits(&mut right);
                let a_number = a.trim_start_matches('0');
                let b_number = b.trim_start_matches('0');
                let order = a_number
                    .len()
                    .cmp(&b_number.len())
                    .then_with(|| a_number.cmp(b_number))
                    .then_with(|| a.len().cmp(&b.len()));
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(a), Some(b)) => {
                let order = a
                    .to_lowercase()
                    .collect::<String>()
                    .cmp(&b.to_lowercase().collect::<String>());
                if order != Ordering::Equal {
                    return order;
                }
                left.next();
                right.next();
            }
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
        }
    }
}

fn take_digits(chars: &mut Peekable<Chars<'_>>) -> String {
    let mut digits = String::new();
    while chars.peek().is_some_and(|c| c.is_ascii_digit()) {
        if let Some(digit) = chars.next() {
            digits.push(digit);
        }
    }
    digits
}

pub fn register(conn: &Connection) -> rusqlite::Result<()> {
    conn.create_collation("NATURAL_NOCASE", compare)
}

#[cfg(test)]
mod tests {
    use super::{compare, register};
    use rusqlite::Connection;
    use std::cmp::Ordering;

    #[test]
    fn compares_digit_runs_by_numeric_value_without_integer_limits() {
        assert_eq!(compare("Bin 2", "Bin 11"), Ordering::Less);
        assert_eq!(
            compare("Bin 999999999999999999999", "Bin 1000000000000000000000"),
            Ordering::Less
        );
        assert_eq!(compare("bin 2", "Bin 10"), Ordering::Less);
        assert_eq!(compare("Bin 2", "Bin 02"), Ordering::Less);
    }

    #[test]
    fn sqlite_collation_orders_names_naturally_and_without_case() {
        let conn = Connection::open_in_memory().expect("open database");
        register(&conn).expect("register natural collation");
        conn.execute_batch(
            "CREATE TABLE location(name TEXT);
             INSERT INTO location VALUES ('Shelf 12'),('Shelf 2'),('Shelf 1'),('shelf 11');",
        )
        .expect("insert locations");

        let names = conn
            .prepare("SELECT name FROM location ORDER BY name COLLATE NATURAL_NOCASE")
            .expect("prepare natural ordering")
            .query_map([], |row| row.get::<_, String>(0))
            .expect("query locations")
            .collect::<rusqlite::Result<Vec<_>>>()
            .expect("read locations");

        assert_eq!(names, ["Shelf 1", "Shelf 2", "shelf 11", "Shelf 12"]);
    }
}
