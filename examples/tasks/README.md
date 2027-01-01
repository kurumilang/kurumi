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

The HTTP bridge accepts one request per connection, with a 32 KiB header limit, a 1 MiB body limit, and a five-second read deadline. Send a Content-Length for request bodies. Chunked uploads are unsupported. Use `HttpServer.bind_tls` for HTTPS. The server SDK also supports PUT, PATCH, DELETE, path captures, `req.header("Accept")` and `req.query_param("page")`. Lookups return the first value.

## WebSocket client

With a separate local echo server running, use `src/socket "$HTTP" ws://127.0.0.1:9000/echo hello`. The client sends a text frame and waits asynchronously for up to five seconds. Connecting and sending are synchronous. The tasks server does not accept WebSocket upgrades.

## HTTPS and streaming

Build `src/feed.krm` and `src/echo.krm` from this directory using the same CLI. The following Linux commands create a temporary certificate for localhost. Keep the private key outside the repository.

```sh
"$BIN/kurumi" build src/feed.krm
"$BIN/kurumi" build src/echo.krm
TLS="$(mktemp -d)"
openssl req -x509 -newkey rsa:2048 -nodes -days 1 -subj /CN=localhost -addext subjectAltName=DNS:localhost -keyout "$TLS/key.pem" -out "$TLS/cert.pem"
src/feed "$HTTP" "$TLS/cert.pem" "$TLS/key.pem"
```

Use `curl --cacert /absolute/path/to/cert.pem https://localhost:PORT/status` in another terminal within ten seconds. The endpoint emits two newline-delimited JSON records. A mismatched hostname must fail verification. For deployments supply a PEM certificate chain in leaf-first order and its matching unencrypted PEM key. Restart to load changes. These listeners bind to IPv4 loopback only.

`api.stream(request.id, content_type)` consumes the request once. Write nonempty UTF-8 chunks up to 64 KiB and call `finish()` to drain. A full eight-chunk queue returns a backpressure error. Each network write has a five-second deadline. Streams end on connection close and time out after 30 seconds without a chunk. Use an application-level final record if receivers must distinguish success from a lost connection. A successful write means queued, not delivered.

## WebSocket listener

Run `src/echo "$HTTP"` and connect with `src/socket "$HTTP" ws://127.0.0.1:PORT/echo hello`. For WSS pass the certificate and key as two additional arguments to echo. Use a client that trusts the issuer. The built-in client uses public WebPKI roots.

The dedicated listener accepts any upgrade path. It does not authenticate clients. Each call to `accept(timeout_ms)` accepts one peer and sets its I/O deadline, from 1 to 120000 ms. Text and binary messages are limited to 1 MiB. Use `send_bytes` with `receive_bytes`, or `send_text` with `receive_text`. A mismatched receive closes the socket. Ping payloads can contain up to 125 bytes. Poll or receive regularly to service control frames. A failed or cancelled write invalidates the connection. Close each peer, then the listener, then the driver. The bridge limits open sockets to 64 and listeners to 16 per protocol.

A concurrent bridge caller can close a listener to cancel its pending accept, including an in-progress upgrade. Closing a peer interrupts a blocked receive before the close handshake. An interrupted send drops the socket because the frame may be incomplete. The synchronous calls still block their calling thread. Use short deadlines if the same thread must also drive shutdown.
