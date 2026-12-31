# Local database clients

Build the shared library from the repository root with `cargo build --locked -p kurumi-data-bridge`. On Linux the build requires OpenSSL development headers and pkg-config. From your application directory, run `kurumi add data --path /path/to/kurumi/packages/data`.

This example expects a disposable Redis instance on loopback. Replace the library path with your local build.

```kurumi
import data.client.Drivers

fn main() {
    let db = expect(Drivers.open("/path/to/kurumi/target/debug/libkurumi_data_bridge.so"), "open")
    let cache = expect(db.redis(6379), "connect")
    let saved = expect(cache.set("example", "hello", 30), "set")
    print(unwrap_or(expect(cache.get("example"), "get"), "missing"))
    let closed = expect(cache.close(), "close")
    expect(db.close(), "unload")
}
```

All operations return a `Result`. Connections use IPv4 loopback without TLS or passwords. Use an isolated development service. Never expose an unauthenticated database to a network.

- `redis(port)` supports `set` (boolean success, TTL in seconds, zero disables expiry), `get` (optional string) and `delete` (count).
- `postgres(port, database, user)` binds one JSON parameter. For example, `query_json("SELECT $1::jsonb", "42")` returns the JSON text `42`. Return one row with one JSON or JSONB column. Use `exec` for an affected-row count. Keep SQL text fixed and pass values separately.
- `mongo(port, database)` accepts JSON objects in `insert(collection, document_json)` and `find_one(collection, filter_json)`. Results contain the inserted ID or the matching document as JSON. A missing document returns JSON `null`.

Close each session before unloading its driver. Up to 64 sessions can connect or remain open at once. Concurrent calls on one busy session return an error. Requests and encoded replies are limited to 4 MiB. A five-second request timeout invalidates the session. Check the server state before retrying a write because it may already have succeeded.
