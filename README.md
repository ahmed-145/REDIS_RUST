# REDIS_RUST

[![CI](https://github.com/ahmed-145/REDIS_RUST/actions/workflows/ci.yml/badge.svg)](https://github.com/ahmed-145/REDIS_RUST/actions/workflows/ci.yml)
[![Licence AGPL-3.0](https://img.shields.io/badge/licence-AGPL--3.0-blue)](LICENSE)

A small in-memory Rust server for strings, lists, sets and sorted sets.

## Run locally

With stable Rust and Cargo installed, run `cargo run --locked`. The server listens
on `127.0.0.1:7635`. Standard RESP2 clients can connect. In another terminal, try

```sh
redis-cli -2 -h 127.0.0.1 -p 7635 SET greeting "hello world"
redis-cli -2 -h 127.0.0.1 -p 7635 GET greeting
redis-cli -2 -p 7635 ZADD leaderboard 2.5 alice
redis-cli -2 -p 7635 ZRANGE leaderboard 0 -1 withscores
```

## Supported commands

Commands and options are case-insensitive. Each request takes one key.
Use RESP2 arrays of bulk strings for arbitrary bytes, including spaces, NUL
and line breaks. Inline requests use whitespace separators and one line per command.

| Type | Syntax |
| --- | --- |
| Strings | `SET key value [EXP seconds]` |
| Strings | `GET key` |
| Strings | `INCR key` |
| All types | `EXISTS key` |
| All types | `DEL key` |
| Lists | `LPUSH key value` |
| Lists | `RPUSH key value` |
| Lists | `LPOP key` |
| Lists | `RPOP key` |
| Lists | `LRANGE key start stop` |
| Sets | `SADD key member` |
| Sets | `SREM key member` |
| Sets | `SISMEMBER key member` |
| Sets | `SMEMBERS key` |
| Sorted sets | `ZADD key score member` |
| Sorted sets | `ZREM key member` |
| Sorted sets | `ZSCORE key member` |
| Sorted sets | `ZRANGE key start stop [withscores]` |

Ranges are inclusive. Use nonnegative indices or `-1` for the final stop.
Sorted sets order members by score and then by member bytes. The score option
returns alternating members and scores. Set iteration order is unspecified.

Each type has its own namespace. A key can exist in multiple namespaces.
`EXISTS` returns 1 if any contains the key. `DEL` removes all copies and
returns 1 if any existed. String expiry is lazy. Plain `SET` clears an earlier
deadline. `INCR` preserves a live deadline and checks signed 64-bit overflow.

## Try it

Start the server with `cargo run --locked`. It listens on `127.0.0.1:7635`.
Any RESP2 client can send the commands listed above.

In another terminal, run `redis-cli -2 -h 127.0.0.1 -p 7635`.
This session was recorded with `redis-cli` 7.0.15.

```text
127.0.0.1:7635> SET n 41
OK
127.0.0.1:7635> GET n
"41"
127.0.0.1:7635> INCR n
(integer) 42
127.0.0.1:7635> LPUSH l a
(integer) 1
127.0.0.1:7635> LRANGE l 0 -1
1) "a"
127.0.0.1:7635> SADD s blue
(integer) 1
127.0.0.1:7635> SMEMBERS s
1) "blue"
127.0.0.1:7635> ZADD z 2.5 alice
(integer) 1
127.0.0.1:7635> ZRANGE z 0 -1 withscores
1) "alice"
2) "2.5"
127.0.0.1:7635> DEL n
(integer) 1
127.0.0.1:7635> quit
```

## Concurrency

Tokio runs one task per TCP connection and processes pipelined commands in
order on that connection. Each operation locks shared state individually.
`GET` checks expiry and reads the value in separate lock acquisitions,
rechecking expiry before returning a value. Other commands take a write
lock across all namespaces, so simultaneous increments cannot lose updates.
Slow operations can delay other clients.

## Limits and checks

RESP3, authentication, multiple-key commands, general negative indexing
and standalone expiry commands are not implemented. A RESP2 request can
contain up to 1,024 arguments and 16 MiB of bulk payload in total.
Inline lines are limited to 64 KiB including the newline.

Run `cargo fmt --check`, `cargo clippy --all-targets --locked -- -D warnings`
and `cargo test --locked`. The TCP tests bind ephemeral loopback ports.
