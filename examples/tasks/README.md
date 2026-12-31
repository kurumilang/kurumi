# Tasks over HTTP and SQLite

Build the native bridges and the four Kurumi programs from the repository root on Linux. The commands assume the default Cargo target directory and an existing Rust toolchain with the locked dependencies available.

```sh
cargo build --locked -p kurumi -p kurumi-http-bridge -p kurumi-sqlite-bridge
BIN="$PWD/target/debug"
HTTP="$BIN/libkurumi_http_bridge.so"
SQL="$BIN/libkurumi_sqlite_bridge.so"
cd examples/tasks
for name in main server client socket; do
    "$BIN/kurumi" build "src/$name.krm"
done
DB="$(mktemp)"
src/main "$SQL" "$DB" "Read the docs"
src/server "$HTTP" "$SQL" "$DB" 1
```

The server prints its loopback port. In another terminal, from the repository root, replace PORT with that number and run the client within ten seconds.

```sh
examples/tasks/src/client "$PWD/target/debug/libkurumi_http_bridge.so" http://127.0.0.1:PORT/tasks "Review the example"
```

The client posts a JSON title and lists the first 100 tasks. Each of the two asynchronous workers handles one request in this configuration and stops after ten seconds of inactivity. The server closes its listener and database after both workers finish. Run `src/main "$SQL" "$DB"` in the first terminal to read the saved rows.

POST requires `Content-Type: application/json` and a nonblank title of up to 200 characters. The example returns 415 for a different media type, 400 for an invalid title and 500 for a database error. It uses SQL parameters. Database calls are synchronous.

The HTTP bridge accepts one request per connection, with a 32 KiB header limit, a 1 MiB body limit, and a five-second read deadline. Send a Content-Length for request bodies. Chunked uploads and TLS termination are unsupported. The server SDK also supports PUT, PATCH, DELETE, path captures, `req.header("Accept")` and `req.query_param("page")`. Lookups return the first value.

## WebSocket client

With a separate local echo server running, use `src/socket "$HTTP" ws://127.0.0.1:9000/echo hello`. The client sends a text frame and waits asynchronously for up to five seconds. Connecting and sending are synchronous. The tasks server does not accept WebSocket upgrades.
