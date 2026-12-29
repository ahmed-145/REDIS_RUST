use crate::database::{Bytes, Database};
use tokio::time::{Duration, Instant};

#[derive(Default, Clone)]
pub struct Engine(Database);
type Reply = Result<Bytes, &'static str>;

fn integer(n: i64) -> Bytes {
    format!(":{n}\r\n").into_bytes()
}
fn bulk(value: Option<&[u8]>) -> Bytes {
    let Some(v) = value else {
        return b"$-1\r\n".to_vec();
    };
    [format!("${}\r\n", v.len()).as_bytes(), v, b"\r\n"].concat()
}
fn array(values: Vec<Bytes>) -> Bytes {
    let mut out = format!("*{}\r\n", values.len()).into_bytes();
    for v in values {
        out.extend(bulk(Some(&v)));
    }
    out
}
// Only numeric arguments are text. Keys and payloads stay as bytes.
fn number<T: std::str::FromStr>(bytes: &[u8], error: &'static str) -> Result<T, &'static str> {
    std::str::from_utf8(bytes)
        .ok()
        .and_then(|s| s.parse().ok())
        .ok_or(error)
}
fn range(start: &[u8], end: &[u8], len: usize) -> Result<(usize, usize), &'static str> {
    let start: usize = number(start, "Invalid start index")?;
    let end = if end == b"-1" {
        len
    } else {
        let last: usize = number(end, "Invalid end index")?;
        if last < start {
            return Err("End index must not be less than start index");
        }
        last.saturating_add(1)
    };
    Ok((start, end.saturating_sub(start)))
}

impl Engine {
    pub async fn execute(&self, args: &[Bytes]) -> Bytes {
        self.run(args)
            .await
            .unwrap_or_else(|e| format!("-ERR {e}\r\n").into_bytes())
    }

    async fn run(&self, args: &[Bytes]) -> Reply {
        let Some((name, rest)) = args.split_first() else {
            return Err("empty command");
        };
        let name = name.to_ascii_uppercase();
        let cmd = name.as_slice();
        let arity = "wrong number of arguments";
        let valid = match cmd {
            b"GET" | b"DEL" | b"EXISTS" | b"INCR" | b"LPOP" | b"RPOP" | b"SMEMBERS" => {
                rest.len() == 1
            }
            b"LPUSH" | b"RPUSH" | b"SADD" | b"SREM" | b"SISMEMBER" | b"ZREM" | b"ZSCORE" => {
                rest.len() == 2
            }
            b"ZADD" | b"LRANGE" => rest.len() == 3,
            b"SET" => rest.len() == 2 || (rest.len() == 4 && rest[2].eq_ignore_ascii_case(b"EXP")),
            b"ZRANGE" => {
                rest.len() == 3 || (rest.len() == 4 && rest[3].eq_ignore_ascii_case(b"WITHSCORES"))
            }
            _ => return Err("unknown command"),
        };
        if !valid {
            return Err(arity);
        }
        let key = &rest[0];
        if cmd == b"GET" {
            return Ok(bulk(self.0.get(key).await.as_deref()));
        }
        let mut db = self.0.store.write().await;
        db.purge(key);
        match cmd {
            b"SET" => {
                if let Some(ttl) = rest.get(3) {
                    let error = "Invalid time to live value";
                    let deadline = Instant::now()
                        .checked_add(Duration::from_secs(number(ttl, error)?))
                        .ok_or(error)?;
                    db.expiry.insert(key.clone(), deadline);
                } else {
                    db.expiry.remove(key);
                }
                db.strings.insert(key.clone(), rest[1].clone());
                Ok(b"+OK\r\n".to_vec())
            }
            b"INCR" => {
                let error = "value is not an integer or out of range";
                let old: i64 = db
                    .strings
                    .get(key)
                    .map(|v| number(v, error))
                    .transpose()?
                    .unwrap_or(0);
                let next = old.checked_add(1).ok_or(error)?;
                db.strings
                    .insert(key.clone(), next.to_string().into_bytes());
                Ok(integer(next))
            }
            b"DEL" => Ok(integer(db.delete(key) as i64)),
            b"EXISTS" => Ok(integer(db.exists(key) as i64)),
            b"LPUSH" | b"RPUSH" => {
                let list = db.lists.entry(key.clone()).or_default();
                if cmd == b"LPUSH" {
                    list.push_front(rest[1].clone())
                } else {
                    list.push_back(rest[1].clone())
                }
                Ok(integer(list.len() as i64))
            }
            b"LPOP" | b"RPOP" => {
                let value = db.lists.get_mut(key).and_then(|list| {
                    if cmd == b"LPOP" {
                        list.pop_front()
                    } else {
                        list.pop_back()
                    }
                });
                if db.lists.get(key).is_some_and(|l| l.is_empty()) {
                    db.lists.remove(key);
                }
                Ok(bulk(value.as_deref()))
            }
            b"LRANGE" => {
                let list = db.lists.get(key);
                let (start, count) = range(&rest[1], &rest[2], list.map_or(0, |l| l.len()))?;
                Ok(array(
                    list.into_iter()
                        .flatten()
                        .skip(start)
                        .take(count)
                        .cloned()
                        .collect(),
                ))
            }
            b"SADD" => Ok(integer(
                db.sets
                    .entry(key.clone())
                    .or_default()
                    .insert(rest[1].clone()) as i64,
            )),
            b"SREM" => {
                let removed = db.sets.get_mut(key).is_some_and(|s| s.remove(&rest[1]));
                if db.sets.get(key).is_some_and(|s| s.is_empty()) {
                    db.sets.remove(key);
                }
                Ok(integer(removed as i64))
            }
            b"SISMEMBER" => Ok(integer(
                db.sets.get(key).is_some_and(|s| s.contains(&rest[1])) as i64,
            )),
            b"SMEMBERS" => Ok(array(
                db.sets.get(key).into_iter().flatten().cloned().collect(),
            )),
            b"ZADD" => {
                let score: f64 = number(&rest[1], "Invalid score")?;
                if score.is_nan() {
                    return Err("Invalid score");
                }
                Ok(integer(
                    db.sorted
                        .entry(key.clone())
                        .or_default()
                        .add(rest[2].clone(), score) as i64,
                ))
            }
            b"ZREM" => {
                let removed = db.sorted.get_mut(key).is_some_and(|s| s.remove(&rest[1]));
                if db.sorted.get(key).is_some_and(|s| s.ordered.is_empty()) {
                    db.sorted.remove(key);
                }
                Ok(integer(removed as i64))
            }
            b"ZSCORE" => {
                let score = db
                    .sorted
                    .get(key)
                    .and_then(|s| s.score(&rest[1]))
                    .map(|n| n.to_string().into_bytes());
                Ok(bulk(score.as_deref()))
            }
            b"ZRANGE" => {
                let sorted = db.sorted.get(key).map(|s| &s.ordered);
                let (start, count) = range(&rest[1], &rest[2], sorted.map_or(0, |s| s.len()))?;
                let mut values = Vec::new();
                for (score, member) in sorted.into_iter().flatten().skip(start).take(count) {
                    values.push(member.clone());
                    if rest.len() == 4 {
                        values.push(score.to_string().into_bytes())
                    }
                }
                Ok(array(values))
            }
            _ => unreachable!(),
        }
    }
}

#[cfg(test)]
async fn command_parser(db: &Database, command: &str) -> Result<String, String> {
    let line = format!("{command}\r\n");
    let args = crate::protocol::read_request(&mut line.as_bytes())
        .await
        .unwrap()
        .unwrap();
    Engine(db.clone())
        .run(&args)
        .await
        .map(|v| String::from_utf8(v).unwrap())
        .map_err(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn del_returns_integer_for_hit_and_miss() {
        let db = Database::new();
        command_parser(&db, "SET key value").await.unwrap();
        assert_eq!(command_parser(&db, "DEL key").await.unwrap(), ":1\r\n");
        assert_eq!(command_parser(&db, "DEL key").await.unwrap(), ":0\r\n");
    }

    #[tokio::test]
    async fn sismember_returns_integer_for_hit_and_misses() {
        let db = Database::new();
        command_parser(&db, "SADD colors blue").await.unwrap();
        for (command, expected) in [
            ("SISMEMBER colors blue", ":1\r\n"),
            ("SISMEMBER colors red", ":0\r\n"),
            ("SISMEMBER missing blue", ":0\r\n"),
        ] {
            assert_eq!(command_parser(&db, command).await.unwrap(), expected);
        }
    }

    #[tokio::test]
    async fn lrange_parses_key_before_indices() {
        let db = Database::new();
        command_parser(&db, "RPUSH items first").await.unwrap();
        command_parser(&db, "RPUSH items second").await.unwrap();
        let result = command_parser(&db, "LRANGE items 1 1").await.unwrap();
        assert_eq!(result, "*1\r\n$6\r\nsecond\r\n");
    }

    #[tokio::test]
    async fn zadd_parses_key_then_score_then_member() {
        let db = Database::new();
        let reply = command_parser(&db, "ZADD leaderboard 2.5 alice")
            .await
            .unwrap();
        assert_eq!(reply, ":1\r\n");
        assert_eq!(db.zscore("leaderboard", "alice").await, Some(2.5));
    }

    #[tokio::test]
    async fn invalid_exp_and_reversed_ranges_return_errors() {
        let db = Database::new();
        command_parser(&db, "RPUSH items first").await.unwrap();
        command_parser(&db, "ZADD leaderboard 1 alice")
            .await
            .unwrap();
        for (command, expected) in [
            ("SET key value EXP nope", "Invalid time to live value"),
            (
                "LRANGE items 2 0",
                "End index must not be less than start index",
            ),
            (
                "ZRANGE leaderboard 2 0",
                "End index must not be less than start index",
            ),
        ] {
            assert_eq!(command_parser(&db, command).await.unwrap_err(), expected);
        }
        assert_eq!(db.get("key").await, None);
    }

    #[test]
    fn readme_omits_unsupported_ttl_and_withscores() {
        let readme = include_str!("../../README.md");
        assert!(!readme.contains("TTL <key>"));
        assert!(!readme.contains("WITHSCORES"));
    }
}
