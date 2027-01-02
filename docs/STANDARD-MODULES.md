# Standard modules

The compiler embeds these modules. Applications can import them without setting up a package directory.

## Collections

```kurumi
import std.iter.sorted_by
import std.iter.filter
import std.iter.map
import std.iter.fold

fn main() {
    let ordered = sorted_by([3, 1, 2], fn(a: int, b: int) -> bool { return a < b })
    let keep = filter(ordered, fn(n: int) -> bool { return n > 1 })
    let squares = map(keep, fn(n: int) -> int { return n * n })
    print(fold(squares, 0, fn(a: int, b: int) -> int { return a + b }))
}
```

`sorted_by` returns a stable sorted copy. Supply a strict less-than comparator. The original list retains its order. `std.iter` also provides `find`, `any`, `all`, `count`, `take`, `skip` and `reverse`.

```kurumi
import std.queue.queue
import std.queue.enqueue
import std.queue.dequeue
import std.deque.deque
import std.deque.push_front
import std.deque.push_back
import std.deque.pop_front
import std.deque.pop_back
import std.deque.to_list

fn main() {
    let jobs = queue<int>()
    enqueue(jobs, 42)
    print(unwrap_or(dequeue(jobs), -1))
    let names = deque<str>()
    push_back(names, "Ada")
    push_front(names, "Jo")
    print(to_list(names).join(","))
    print(unwrap_or(pop_front(names), "empty"))
    print(unwrap_or(pop_back(names), "empty"))
}
```

Removal returns `None` on an empty collection. Queue and deque handles share their storage when copied. `to_list` returns a snapshot.

## Text and CSV

```kurumi
import std.text.StringBuilder
import std.text.slice
import std.regex.is_match
import std.csv.parse
import std.csv.encode

fn main() {
    let b = StringBuilder.new()
    b.append("straße")
    print(b.finish().to_upper())
    print(unwrap_or(slice(b.finish(), 4, 5), "out of range"))
    print(expect(is_match("^[a-z]+$", "kurumi"), "pattern"))
    b.clear()
    let rows = expect(parse("name,city\nZoë,İzmir\n"), "parse")
    print(expect(encode(rows), "encode"))
}
```

`slice` uses a half-open range of Unicode scalar indices. Invalid bounds return `None`. Casing uses the Rust standard library’s locale-independent Unicode mappings, which can change length. Regex matching returns an error for invalid patterns, patterns larger than 64 KiB or excessive compiled size. Each call compiles the pattern.

CSV accepts UTF-8, commas, LF or CRLF, doubled quotes and embedded quoted newlines. Malformed quotes return `Err`. The encoder quotes all fields and emits CRLF. A row must contain at least one field. Parsing is eager.

## Digests and authentication

```kurumi
import std.crypto.sha256
import std.crypto.hmac_sha256
import std.crypto.secure_eq
import std.crypto.random.bytes
import std.encoding.hex_encode

fn main() {
    let payload = "message".to_bytes()
    print(hex_encode(sha256(payload)))
    let key = expect(bytes(32), "random")
    let tag = hmac_sha256(key, payload)
    print(secure_eq(tag, hmac_sha256(key, payload)))
}
```

SHA-256 and HMAC-SHA-256 return 32 bytes. `secure_eq` uses `subtle` for equal-length byte slices. Different lengths return false early. Keep the key private. Use a password-hashing library for password storage.

## Time and process deadlines

```kurumi
import std.time.parse_rfc3339
import std.time.format_rfc3339
import std.duration.Duration
import std.process.output_timeout

fn main() {
    let ts = expect(parse_rfc3339("2026-01-01T00:00:00Z"), "date")
    print(expect(format_rfc3339(ts, 180), "offset"))
    let Some(a) = Duration.from_seconds(2) else { return }
    let Some(b) = Duration.from_millis(500) else { return }
    let Some(limit) = a.checked_add(b) else { return }
    let (code, out, err) = expect(output_timeout("/bin/echo", ["hello"], limit.as_millis()), "echo")
    print(code)
    print(out)
    print(err)
}
```

Parsing returns whole Unix seconds. Formatting takes an offset in minutes from −1439 to 1439. Invalid dates, offsets or unrepresentable values return errors. Named time zones and daylight-saving rules are outside this API. Duration constructors and addition return `None` on negative input or overflow.

`output_timeout` runs a command directly, captures UTF-8 stdout and stderr separately and accepts 1 to 2147483647 milliseconds. Nonzero exits return their status. On timeout the runtime kills the process group and reaps the child. Descendants that leave that group can outlive the command. The function blocks its caller.

## Files

```kurumi
import std.fs.size
import std.fs.modified_unix
import std.fs.is_symlink
import std.fs.temp_file
import std.fs.remove_file
import std.walk.files

fn main() {
    let path = expect(temp_file("."), "temporary file")
    print(expect(size(path), "size"))
    print(expect(modified_unix(path), "mtime"))
    print(expect(is_symlink(path), "link"))
    expect(remove_file(path), "cleanup")
    for name in expect(files("src"), "walk") { print(name) }
}
```

Metadata describes the link itself. The walker skips symbolic links, returns regular file paths and reports metadata or directory-read errors. Use it on a trusted, stable tree. Temporary files are created exclusively with mode 0600 and require explicit removal. See [file_tool.krm](../examples/file_tool.krm) for a file search and copy CLI.

## Command lines, configuration and logs

Build [config_cli.krm](../examples/config_cli.krm) with `kurumi build examples/config_cli.krm` and run `examples/config_cli --name=İpek`.

- `std.args.parse_args(args())` skips the program name. Long flags store the string `true`. Use `--key=value` for values, including empty strings or additional equals signs. A standalone `--` ends option processing. Short options are positional. Duplicate or missing names return an error.
- `std.config.parse_config(text)` trims keys and values, skips blank lines and whole-line comments starting with `#`, and splits at the first equals sign. It returns a string map or a line-numbered error for a duplicate key or malformed line. Read the file separately so I/O errors remain distinct. No variable substitution occurs.
- `std.log.record("info", "greeting", "Hello")` returns a single JSON object as text. Print it to emit one line. It escapes quotes and line breaks but does not redact sensitive values.

## Priority queues

Use `std.priority_queue.priority_queue<T>()` for jobs ranked by integer priority. Lower numbers come out first. `push(queue, priority, value)` adds an item and `pop(queue)` removes the next item. Both take logarithmic time in the number of entries. `peek(queue)` reads the next item without removing it, and `len(queue)` returns the item count. Empty reads return `None`. Items with the same priority have no guaranteed order.

See the [runnable job queue](../examples/essentials/41_priority_queue.krm).
